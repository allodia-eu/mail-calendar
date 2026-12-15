//! Reading a picture into the composer body, from disk or from bytes a host already holds.
//!
//! A file dropped on the composer can go two ways: attached, which stays a host-staged path Rust
//! streams from disk on send, or **shown in the message**, which needs the bytes inside the editor
//! document as a `data:` URI (`mailcal_composer::DraftAttachment::data_url`). This is the second,
//! and it lives in the core so all four clients inherit one answer to the three questions a host
//! would otherwise each answer differently: how large is too large, what counts as a picture, and
//! what the URI looks like.
//!
//! [`image_data_url_from_bytes`] is the same answer for a picture that never had a path: one on the
//! clipboard, which a host reads straight out of the desktop's own store. Writing those bytes to a
//! temporary file to give them a path would put the user's clipboard on disk to answer a question
//! about its first eight.
//!
//! **The file's name is not the check.** A host hands over whatever the user dropped, and an
//! extension (or a desktop environment's guess at a media type) describes the file rather than
//! proves it. So the bytes are sniffed, exactly as an avatar's are, and only the raster formats
//! every platform decodes natively pass. SVG can never pass: it has no magic number and is
//! script-capable.

use std::path::Path;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use mailcal_viewmodel::raster_media_type;

/// The largest picture that may be shown in the message body.
///
/// Base64 inflates by a third and the whole document crosses the FFI as one string, so the cost of
/// a picture in the body is several times its size on disk. Well above a screenshot or a phone
/// photo, well below what a mail server accepts; a larger file is still attachable, which is what
/// the other answer to the drop question is for.
pub const MAX_INLINE_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

/// The `data:image/…;base64,…` URI for the picture at `path`, or `None` when it is not a raster
/// image, is larger than the cap above, or cannot be read.
///
/// Reads the whole file, so a host calls it off whatever thread draws its window.
pub fn image_data_url(path: &Path) -> Option<String> {
    // Asked of the metadata before the read, so an oversized file is refused without being pulled
    // into memory first. `image_data_url_from_bytes` asks again, of bytes a caller already holds.
    let length = std::fs::metadata(path).ok()?.len();
    if length > MAX_INLINE_IMAGE_BYTES {
        log::info!("composer: picture of {length} bytes refused as oversized");
        return None;
    }
    image_data_url_from_bytes(&std::fs::read(path).ok()?)
}

/// The `data:image/…;base64,…` URI for a picture a host already holds in memory, or `None` when the
/// bytes are not a raster image or are larger than the cap above.
///
/// The clipboard is why this exists: a pasted picture has no path, and the answer to "may this go
/// in the message" must not therefore be a different one. Same cap, same sniff, same URI.
pub fn image_data_url_from_bytes(bytes: &[u8]) -> Option<String> {
    let length = bytes.len() as u64;
    if length > MAX_INLINE_IMAGE_BYTES {
        log::info!("composer: picture of {length} bytes refused as oversized");
        return None;
    }
    let Some(media_type) = raster_media_type(bytes) else {
        log::info!("composer: picture refused: not a raster image");
        return None;
    };
    Some(format!(
        "data:{media_type};base64,{}",
        STANDARD.encode(bytes)
    ))
}

/// Whether the file at `path` is a picture a client may decode for a thumbnail: a raster image by
/// its bytes, no larger than the cap above. Reads only the first bytes, so it is cheap enough to
/// ask of every file a composer is handed.
pub fn is_raster_picture(path: &Path) -> bool {
    use std::io::Read;
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() > MAX_INLINE_IMAGE_BYTES {
        return false;
    }
    let mut head = [0u8; 16];
    let read = std::fs::File::open(path).and_then(|mut file| file.read(&mut head));
    read.is_ok_and(|read| raster_media_type(&head[..read]).is_some())
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_INLINE_IMAGE_BYTES, image_data_url, image_data_url_from_bytes, is_raster_picture,
    };

    /// A 1×1 transparent PNG.
    const PNG: &[u8] = &[
        0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', 0, 0, 0, 0x0d, b'I', b'H', b'D', b'R',
    ];

    #[test]
    fn a_picture_becomes_a_base64_data_uri_and_a_non_picture_becomes_nothing() {
        let scratch = tempfile::tempdir().expect("temp dir");
        let dir = scratch.path();
        let picture = dir.join("shot.png");
        std::fs::write(&picture, PNG).expect("write picture");
        // The extension says PNG and the bytes say otherwise; the bytes decide.
        let liar = dir.join("logo.png");
        std::fs::write(&liar, b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>").expect("write");

        let url = image_data_url(&picture).expect("a raster file yields a data URI");
        assert!(url.starts_with("data:image/png;base64,"), "{url}");
        assert!(image_data_url(&liar).is_none());
        assert!(image_data_url(&dir.join("absent.png")).is_none());
        assert!(is_raster_picture(&picture));
        assert!(!is_raster_picture(&liar));
        assert!(!is_raster_picture(&dir.join("absent.png")));
        assert!(!is_raster_picture(dir));
    }

    #[test]
    fn bytes_off_a_clipboard_meet_the_same_sniff_as_a_file() {
        // A pasted picture has no path, so it cannot be checked the way a dropped file is. It must
        // still be checked the same: an SVG on the clipboard is script-capable wherever it came
        // from.
        let url = image_data_url_from_bytes(PNG).expect("a raster picture yields a data URI");
        assert!(url.starts_with("data:image/png;base64,"), "{url}");
        assert!(
            image_data_url_from_bytes(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>").is_none()
        );
        assert!(image_data_url_from_bytes(b"%PDF-1.7").is_none());
        assert!(image_data_url_from_bytes(b"").is_none());
    }

    #[test]
    fn bytes_off_a_clipboard_meet_the_same_cap_as_a_file() {
        // The cap is what keeps a document the FFI carries as one string from being several times
        // the size of the picture in it, and a clipboard is no more exempt from it than a file is.
        let over = usize::try_from(MAX_INLINE_IMAGE_BYTES).expect("cap fits a usize") + 1;
        let mut huge = PNG.to_vec();
        huge.resize(over, 0);
        assert!(image_data_url_from_bytes(&huge).is_none());
    }
}
