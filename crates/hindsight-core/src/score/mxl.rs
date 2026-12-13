//! Reading compressed MusicXML (`.mxl`): a zip whose `META-INF/container.xml` names the root file.

use crate::error::{Error, ErrorKind, Result};
use std::io::{Cursor, Read};

/// Total uncompressed size we are willing to read from one archive (decompression-bomb guard).
const MAX_UNCOMPRESSED: u64 = 256 * 1024 * 1024;
const MAX_CONTAINER: u64 = 1024 * 1024;

/// An `invalid_score` error that names the archive entry.
fn bad(name: &str, why: impl std::fmt::Display) -> Error {
    Error::new(ErrorKind::InvalidScore, format!("{name}: {why}"))
}

/// Read the archive entry `name`, failing when it is larger than `limit` bytes.
fn read_entry(
    zip: &mut zip::ZipArchive<Cursor<&[u8]>>,
    name: &str,
    file_name: &str,
    limit: u64,
) -> Result<Vec<u8>> {
    let entry = zip
        .by_name(name)
        .map_err(|e| bad(file_name, format!("the archive has no `{name}` ({e})")))?;
    let mut out = Vec::new();
    entry.take(limit + 1).read_to_end(&mut out).map_err(|e| {
        bad(
            file_name,
            format!("cannot read `{name}` from the archive ({e})"),
        )
    })?;
    if out.len() as u64 > limit {
        return Err(bad(
            file_name,
            format!("`{name}` is larger than the {limit} byte limit"),
        ));
    }
    Ok(out)
}

/// Extract the root MusicXML document from an `.mxl` archive held in memory.
pub(crate) fn extract_root(bytes: &[u8], file_name: &str) -> Result<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| bad(file_name, format!("is not a valid zip archive ({e})")))?;
    let total: u64 = (0..zip.len())
        .filter_map(|i| zip.by_index_raw(i).ok().map(|f| f.size()))
        .sum();
    if total > MAX_UNCOMPRESSED {
        return Err(bad(file_name, "the archive expands to more than 256 MiB"));
    }
    let container = read_entry(&mut zip, "META-INF/container.xml", file_name, MAX_CONTAINER)?;
    let text = std::str::from_utf8(&container)
        .map_err(|_| bad(file_name, "META-INF/container.xml is not UTF-8"))?;
    let doc = roxmltree::Document::parse(text).map_err(|e| {
        bad(
            file_name,
            format!("META-INF/container.xml is not valid XML ({e})"),
        )
    })?;
    let root_path = doc
        .descendants()
        .filter(|n| n.has_tag_name("rootfile"))
        .filter(|n| {
            // Prefer the MusicXML rootfile when several are listed (for example a PDF rendering).
            n.attribute("media-type")
                .is_none_or(|m| m.contains("musicxml") || m.contains("xml"))
        })
        .find_map(|n| n.attribute("full-path"))
        .ok_or_else(|| bad(file_name, "META-INF/container.xml names no rootfile"))?
        .to_string();
    read_entry(&mut zip, &root_path, file_name, MAX_UNCOMPRESSED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// An archive with the given entries.
    fn build(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, body) in entries {
                w.start_file(*name, opts).unwrap();
                w.write_all(body.as_bytes()).unwrap();
            }
            w.finish().unwrap();
        }
        buf.into_inner()
    }

    const CONTAINER: &str = r#"<container><rootfiles><rootfile full-path="a/score.xml" media-type="application/vnd.recordare.musicxml+xml"/></rootfiles></container>"#;

    #[test]
    fn extracts_the_root_file() {
        let z = build(&[
            ("META-INF/container.xml", CONTAINER),
            ("a/score.xml", "<score-partwise/>"),
        ]);
        assert_eq!(extract_root(&z, "x.mxl").unwrap(), b"<score-partwise/>");
    }

    #[test]
    fn rejects_malformed_archives() {
        assert_eq!(
            extract_root(b"not a zip", "x.mxl").unwrap_err().kind,
            ErrorKind::InvalidScore
        );
        let z = build(&[("a/score.xml", "<score-partwise/>")]);
        let e = extract_root(&z, "x.mxl").unwrap_err();
        assert!(e.message.contains("container.xml"), "{e}");
        let z = build(&[("META-INF/container.xml", CONTAINER)]);
        let e = extract_root(&z, "x.mxl").unwrap_err();
        assert!(e.message.contains("a/score.xml"), "{e}");
        let z = build(&[(
            "META-INF/container.xml",
            "<container><rootfiles/></container>",
        )]);
        assert!(
            extract_root(&z, "x.mxl")
                .unwrap_err()
                .message
                .contains("rootfile")
        );
    }
}
