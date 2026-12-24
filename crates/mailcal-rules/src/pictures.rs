//! What counts as a picture: by its bytes, and inside a `data:` URI. The composer, an avatar and a
//! signature all ask these, so the surfaces cannot come to disagree about a file.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use engine_html::image_media_type;

/// The media type `head` identifies by magic number, or `None` for anything else.
///
/// The list is the one every client decodes natively, and is deliberately closed: a format nothing
/// can render is a broken picture in the recipient's mailbox, and a script-capable one has no
/// business behind an `<img>`.
#[must_use]
pub fn raster_media_type(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if head.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if head.len() >= 12 && head.starts_with(b"RIFF") && &head[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// The media type and bytes of a `data:` image URI.
///
/// Deliberately narrow: only base64 payloads (never percent-encoded ones) and only `image/*`
/// media types that pass `engine_html::image_media_type`'s restricted-name check, so a caller can
/// never attach an executable document under a `cid:` an `<img>` points at. Anything else returns
/// `None`.
#[must_use]
pub fn decode_data_image(uri: &str) -> Option<(String, Vec<u8>)> {
    let body = uri.strip_prefix("data:")?;
    let (media, payload) = body.split_once(";base64,")?;
    let media = image_media_type(media)?;
    // Strict decoding: a payload the encoder would never have produced (bad padding, stray
    // characters) is a signal we do not understand this URI, not something to guess at.
    let bytes = STANDARD.decode(payload).ok()?;
    (!bytes.is_empty()).then_some((media, bytes))
}

#[cfg(test)]
mod tests {
    use super::{decode_data_image, raster_media_type};

    /// The first bytes of a PNG.
    const PNG: &[u8] = &[
        0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', 0, 0, 0, 0x0d, b'I', b'H', b'D', b'R',
    ];

    #[test]
    fn each_raster_format_is_identified_by_its_magic_number() {
        assert_eq!(raster_media_type(PNG), Some("image/png"));
        assert_eq!(raster_media_type(b"\xff\xd8\xff\xe0"), Some("image/jpeg"));
        assert_eq!(raster_media_type(b"GIF89a...."), Some("image/gif"));
        assert_eq!(raster_media_type(b"RIFF____WEBPVP8 "), Some("image/webp"));
    }

    #[test]
    fn a_script_capable_or_unknown_file_is_not_a_picture() {
        // The two that matter: an SVG named `.png` (script-capable, no magic number) and a PDF
        // the user meant to attach rather than show. Neither may reach an `<img>`.
        assert_eq!(
            raster_media_type(b"<svg xmlns=\"http://www.w3.org/2000/svg\">"),
            None
        );
        assert_eq!(raster_media_type(b"%PDF-1.7"), None);
        assert_eq!(raster_media_type(b""), None);
        assert_eq!(raster_media_type(b"RIFF____AVI "), None);
    }

    #[test]
    fn a_base64_image_uri_decodes_and_anything_else_does_not() {
        assert_eq!(
            decode_data_image("data:image/png;base64,iVBORw=="),
            Some(("image/png".to_owned(), vec![0x89, b'P', b'N', b'G']))
        );
        for uri in [
            "data:text/html;base64,PGI+",
            "data:image/png,%89PNG",
            "data:image/png;base64,not base64",
            "data:image/png;base64,",
            "image/png;base64,iVBORw==",
        ] {
            assert_eq!(decode_data_image(uri), None, "{uri}");
        }
    }
}
