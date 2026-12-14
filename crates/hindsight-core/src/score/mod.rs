//! Score import: MusicXML and MXL parsing, consistency, unfolding and sections.

pub(crate) mod consistency;
pub(crate) mod markings;
pub mod model;
pub(crate) mod musicxml;
pub(crate) mod mxl;
pub mod notation;
pub(crate) mod sections;
pub(crate) mod sidecar;
pub(crate) mod unfold;

use crate::error::{Error, ErrorKind, Result};
use crate::paths;
use crate::types::{ImportScore, ReviewStatus, ScoreId, ScoreSummary, Timestamp};
use model::*;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Largest score file we read into memory.
const MAX_SCORE_BYTES: u64 = 256 * 1024 * 1024;

/// A freshly parsed score, ready to be stored.
pub(crate) struct Imported {
    pub summary: ScoreSummary,
    pub structure: ScoreStructure,
    pub notation: notation::Notation,
}

/// The `<stem>.omr.json` path next to `score`.
fn sidecar_candidate(score: &Path) -> Option<PathBuf> {
    let stem = score.file_stem()?.to_string_lossy().into_owned();
    Some(score.with_file_name(format!("{stem}.omr.json")))
}

/// Read and parse a score (and its sidecar). Blocks on file reads; takes no locks.
pub(crate) fn import(req: &ImportScore) -> Result<Imported> {
    // Everything the client gave us is checked before any file is read.
    if let Some(p) = &req.sidecar_path
        && !p.is_absolute()
    {
        return Err(Error::invalid_path(p, "path must be absolute"));
    }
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

    // Sidecar: explicit, else detected next to the score.
    let (sidecar_path, sidecar_detected) = match &req.sidecar_path {
        Some(p) => (Some(p.clone()), false),
        None if req.detect_sidecar => match sidecar_candidate(&req.path).filter(|c| c.is_file()) {
            Some(c) => (Some(c), true),
            None => (None, false),
        },
        None => (None, false),
    };
    let sidecar = match &sidecar_path {
        Some(p) => Some(sidecar::read(p)?),
        None => None,
    };

    let (provenance, review_status) = match (&sidecar, req.provenance) {
        (Some(sc), _) => (
            Provenance {
                kind: ProvenanceKind::Omr,
                omr_tool: Some(sc.tool.clone()),
                omr_tool_version: Some(sc.tool_version.clone()),
                source_pdf: sc.source_pdf.clone(),
                converted_at: sc.converted_at,
                sidecar_review_status: sc.review_status,
                off_machine_uses: Vec::new(),
            },
            // An OMR score always starts unreviewed (FR-004).
            ReviewStatus::Unreviewed,
        ),
        (None, Some(declared)) => (
            Provenance {
                kind: match declared {
                    crate::types::DeclaredProvenance::HandAuthored => ProvenanceKind::HandAuthored,
                    crate::types::DeclaredProvenance::PublisherMusicXml => {
                        ProvenanceKind::PublisherMusicxml
                    }
                },
                omr_tool: None,
                omr_tool_version: None,
                source_pdf: None,
                converted_at: None,
                sidecar_review_status: None,
                off_machine_uses: Vec::new(),
            },
            req.review_status.unwrap_or(ReviewStatus::Unreviewed),
        ),
        (None, None) => {
            return Err(Error::with_detail(
                ErrorKind::InvalidArgument,
                format!(
                    "{file_name} has no OMR sidecar, so its provenance must be declared: pass provenance hand_authored or publisher_musicxml"
                ),
                serde_json::json!({ "argument": "provenance", "allowed": ["hand_authored", "publisher_musicxml"] }),
            ));
        }
    };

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
    build(
        parsed,
        req,
        sha256,
        format,
        sidecar_path,
        sidecar_detected,
        provenance,
        review_status,
    )
}

/// Assemble the imported score from the parsed document, its source facts and provenance.
#[allow(clippy::too_many_arguments)]
fn build(
    parsed: musicxml::Parsed,
    req: &ImportScore,
    sha256: String,
    format: SourceFormat,
    sidecar_path: Option<PathBuf>,
    sidecar_detected: bool,
    provenance: Provenance,
    review_status: ReviewStatus,
) -> Result<Imported> {
    let musicxml::Parsed {
        title,
        part,
        mut measures,
        marks,
        mut notes,
        voices,
        notation,
    } = parsed;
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
            sidecar_path: sidecar_path.map(|p| p.display().to_string()),
            sidecar_detected,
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
