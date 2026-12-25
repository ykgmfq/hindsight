//! Score import: MusicXML and MXL parsing, consistency, unfolding and sections.

pub(crate) mod consistency;
pub(crate) mod markings;
pub mod model;
pub(crate) mod musicxml;
pub(crate) mod mxl;
pub mod notation;
pub(crate) mod sections;
pub(crate) mod unfold;

use crate::error::{Error, ErrorKind, Result};
use crate::paths;
use crate::types::{
    DeclaredProvenance, ImportScore, ReviewStatus, ScoreId, ScoreSummary, Timestamp,
};
use model::*;
use sha2::{Digest, Sha256};
use std::io::Read;

/// Largest score file we read into memory.
const MAX_SCORE_BYTES: u64 = 256 * 1024 * 1024;

/// A freshly parsed score, ready to be stored.
pub(crate) struct Imported {
    pub summary: ScoreSummary,
    pub structure: ScoreStructure,
    pub notation: notation::Notation,
}

/// Read and parse a score. Blocks on file reads; takes no locks.
pub(crate) fn import(req: &ImportScore) -> Result<Imported> {
    let (file, meta) = paths::open_regular_file(&req.path)?;
    if meta.len() > MAX_SCORE_BYTES {
        return Err(Error::new(
            ErrorKind::InvalidScore,
            format!(
                "{}: the file is larger than {} MiB",
                req.path.display(),
                MAX_SCORE_BYTES >> 20
            ),
        ));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(MAX_SCORE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::invalid_path(&req.path, format!("could not be read ({e})")))?;
    let sha256: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let file_name = req
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = req
        .path
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    let (format, xml_bytes) = if bytes.starts_with(b"PK") {
        (SourceFormat::Mxl, mxl::extract_root(&bytes, &file_name)?)
    } else {
        (SourceFormat::Musicxml, bytes)
    };
    let xml = std::str::from_utf8(&xml_bytes).map_err(|_| {
        Error::new(
            ErrorKind::InvalidScore,
            format!("{file_name}: is not UTF-8 text (is it MusicXML?)"),
        )
    })?;
    let parsed = musicxml::parse(xml, &stem, req.part_id.as_deref(), &file_name)?;
    build(parsed, req, sha256, format)
}

/// Assemble the imported score from the parsed document and its source facts.
fn build(
    parsed: musicxml::Parsed,
    req: &ImportScore,
    sha256: String,
    format: SourceFormat,
) -> Result<Imported> {
    let musicxml::Parsed {
        title,
        omr,
        software,
        review_status,
        part,
        mut measures,
        marks,
        mut notes,
        voices,
        notation,
    } = parsed;
    // What the file records wins over what the client declares.
    let review_status = review_status
        .or(req.review_status)
        .unwrap_or(ReviewStatus::Unreviewed);
    let kind = match (&omr, req.provenance) {
        (Some(_), _) => ProvenanceKind::Omr,
        (None, Some(DeclaredProvenance::PublisherMusicXml)) => ProvenanceKind::PublisherMusicxml,
        (None, _) => ProvenanceKind::HandAuthored,
    };
    let (omr_tool, omr_tool_version) = omr.unzip();
    let provenance = Provenance {
        kind,
        omr_tool,
        omr_tool_version,
        software,
        off_machine_uses: Vec::new(),
    };
    let issues = consistency::check(&measures, &voices);
    let consistency = Consistency {
        consistent: issues.is_empty(),
        issues,
    };
    let sections = sections::derive(&measures, &marks);
    sections::assign(&mut measures, &mut notes, &sections);
    let (unfolded, fallback) = unfold::unfold(&measures, &notes);
    let mut warnings = Vec::new();
    if let Some(why) = fallback {
        warnings.push(Warning::new(
            "unfold_fallback",
            format!(
                "the repeat structure could not be unfolded ({why}); the written order is used"
            ),
        ));
    }
    let notation = notation::Notation {
        api_version: crate::API_VERSION.to_string(),
        score_id: ScoreId::generate(),
        part_id: part.id.clone(),
        measures: notation,
    };
    let now = Timestamp::now();
    let size_bytes = std::fs::metadata(&req.path).map(|m| m.len()).unwrap_or(0);
    let summary = ScoreSummary {
        id: notation.score_id.clone(),
        title,
        source: ScoreSource {
            path: req.path.display().to_string(),
            format,
            size_bytes,
            sha256,
        },
        part,
        provenance,
        review_status,
        review_history: vec![ReviewEntry {
            status: review_status,
            changed_at: now,
        }],
        consistency,
        measure_count: measures.len(),
        note_count: notes.len(),
        section_count: sections.len(),
        take_count: 0,
        warnings,
        imported_at: now,
    };
    Ok(Imported {
        summary,
        structure: ScoreStructure {
            measures,
            notes,
            unfolded,
            sections,
        },
        notation,
    })
}
