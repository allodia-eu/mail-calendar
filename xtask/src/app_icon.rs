//! Fails when the Apple app icon set has lost its per-platform shape.
//!
//! macOS draws an asset-catalogue icon as it is, so each `mac` image carries the rounded body of
//! Apple's template with transparent corners and margin, and needs an alpha channel. iOS masks the
//! icon itself and Apple rejects an iOS icon that has an alpha channel at all. A re-cut that skips
//! `generate-appicon.sh`, or a generator that loses either half, builds and ships without a word,
//! so the committed images are read here (`docs/branding.md`, "The launcher icon").

use std::path::Path;

use crate::report::Report;

const SET: &str = "clients/apple/App/Assets.xcassets/AppIcon.appiconset";

/// Runs the check. `Ok(true)` means every `mac` image has alpha and no iOS image does.
///
/// # Errors
///
/// Fails when the set's `Contents.json` cannot be read.
pub(crate) fn run(root: &Path) -> Result<bool, String> {
    let set = root.join(SET);
    let contents = std::fs::read_to_string(set.join("Contents.json"))
        .map_err(|e| format!("{SET}/Contents.json: {e}"))?;
    let mut report = Report::new();
    let mut seen = 0;
    for (idiom, file) in contents.lines().filter_map(entry) {
        seen += 1;
        let path = format!("{SET}/{file}");
        let bytes = match std::fs::read(set.join(file)) {
            Ok(bytes) => bytes,
            Err(e) => {
                report.note(format!("{path}: {e}"));
                continue;
            }
        };
        let Some(alpha) = has_alpha(&bytes) else {
            report.note(format!("{path} is not a PNG."));
            continue;
        };
        match (idiom == "mac", alpha) {
            (true, false) => report.note(format!(
                "{path} has no alpha channel: a mac image is the template's rounded body on a \
                 transparent canvas."
            )),
            (false, true) => report.note(format!(
                "{path} has an alpha channel, which Apple rejects in an iOS icon."
            )),
            _ => {}
        }
    }
    if seen == 0 {
        report.note(format!("{SET}/Contents.json names no images."));
    }

    if report.failed() {
        report.emit();
        eprintln!("ERROR: re-run clients/apple/Scripts/generate-appicon.sh (docs/branding.md).");
        return Ok(false);
    }
    println!("OK: {seen} Apple app icon images, mac ones with alpha and the iOS one without.");
    Ok(true)
}

/// The idiom and file name of one `Contents.json` image line, which the generator writes one per
/// line.
fn entry(line: &str) -> Option<(&str, &str)> {
    Some((field(line, "idiom")?, field(line, "filename")?))
}

fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = &line[line.find(&format!("\"{key}\""))? + key.len() + 2..];
    let rest = &rest[rest.find('"')? + 1..];
    Some(&rest[..rest.find('"')?])
}

/// Whether a PNG carries alpha: an alpha colour type in its header, or a `tRNS` chunk before its
/// pixel data. `None` when the bytes are not a PNG.
fn has_alpha(bytes: &[u8]) -> Option<bool> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if !bytes.starts_with(SIGNATURE) || bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    // Colour types 4 (grey and alpha) and 6 (RGBA) carry an alpha channel.
    if matches!(bytes.get(25)?, 4 | 6) {
        return Some(true);
    }
    let mut at = SIGNATURE.len();
    while let Some(header) = bytes.get(at..at + 8) {
        let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        match &header[4..8] {
            b"tRNS" => return Some(true),
            b"IDAT" | b"IEND" => return Some(false),
            _ => at += 12 + length,
        }
    }
    Some(false)
}

#[cfg(test)]
mod tests {
    use super::{entry, has_alpha};

    fn png(colour_type: u8, chunks: &[&[u8; 4]]) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&[0, 0, 0, 1, 0, 0, 0, 1, 8, colour_type, 0, 0, 0]);
        bytes.extend_from_slice(&[0; 4]);
        for name in chunks {
            bytes.extend_from_slice(&0u32.to_be_bytes());
            bytes.extend_from_slice(*name);
            bytes.extend_from_slice(&[0; 4]);
        }
        bytes
    }

    #[test]
    fn rgba_has_alpha_and_rgb_has_none() {
        assert_eq!(has_alpha(&png(6, &[b"IDAT"])), Some(true));
        assert_eq!(has_alpha(&png(2, &[b"IDAT"])), Some(false));
    }

    #[test]
    fn a_transparency_chunk_before_the_pixels_is_alpha() {
        assert_eq!(has_alpha(&png(3, &[b"PLTE", b"tRNS", b"IDAT"])), Some(true));
        assert_eq!(
            has_alpha(&png(3, &[b"PLTE", b"IDAT", b"tRNS"])),
            Some(false)
        );
    }

    #[test]
    fn other_bytes_are_not_a_png() {
        assert_eq!(has_alpha(b"GIF89a"), None);
    }

    #[test]
    fn an_image_line_gives_its_idiom_and_file() {
        let line = r#"    { "idiom" : "mac", "scale" : "1x", "size" : "16x16", "filename" : "icon_16x16.png" },"#;
        assert_eq!(entry(line), Some(("mac", "icon_16x16.png")));
        assert_eq!(
            entry(r#"  "info" : { "author" : "xcode", "version" : 1 }"#),
            None
        );
    }
}
