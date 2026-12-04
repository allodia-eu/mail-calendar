//! The showcase's welcome mail: the first message in the inbox, so the one the list screenshot
//! opens. One layout for every locale; each locale supplies only its [`WelcomeText`].
//!
//! Its pictures travel inside the message as `multipart/related` parts named by `cid:`, the way a
//! real newsletter's inline images do, so they draw with remote images blocked. The hero has a
//! light and a dark drawing, and the sheet's own `prefers-color-scheme` rule shows the one that
//! matches the page, which the dark render keeps as written (`docs/reading-dark-mode.md`, rule 6).
//! The icons sit on solid tiles that read on either page, so they have one drawing each.
//!
//! Every rule is in the sheet rather than in `style` attributes: an attribute outranks the dark
//! block, which could then not restyle the cards. Each picture in `assets/showcase/welcome/` is
//! the SVG beside it, rasterised at its own size (the hero is drawn at twice the width it is shown
//! at) and encoded as WebP: lossy at quality 90 for the hero, lossless for the icons.

use base64::Engine as _;

/// One locale's words. HTML, already escaped.
pub(super) struct WelcomeText {
    pub(super) eyebrow: &'static str,
    pub(super) title: &'static str,
    pub(super) greeting: &'static str,
    pub(super) intro: &'static str,
    /// Inbox, sync, privacy: each a title and a sentence, in the order of the icons.
    pub(super) features: [(&'static str, &'static str); 3],
    pub(super) sign_off: &'static str,
}

/// An inline picture: its `Content-ID`, media type and bytes.
struct Part {
    cid: &'static str,
    media_type: &'static str,
    bytes: &'static [u8],
}

macro_rules! art {
    ($cid:literal, $file:literal) => {
        Part {
            cid: $cid,
            media_type: "image/webp",
            bytes: include_bytes!(concat!("../../assets/showcase/welcome/", $file)),
        }
    };
}

const PARTS: [Part; 5] = [
    art!("hero-light@showcase.example", "welcome-hero-light.webp"),
    art!("hero-dark@showcase.example", "welcome-hero-dark.webp"),
    art!("icon-inbox@showcase.example", "welcome-icon-inbox.webp"),
    art!("icon-sync@showcase.example", "welcome-icon-sync.webp"),
    art!("icon-private@showcase.example", "welcome-icon-private.webp"),
];

/// The icons' `Content-ID`s, in the order of [`WelcomeText::features`].
const ICONS: [&str; 3] = [
    "icon-inbox@showcase.example",
    "icon-sync@showcase.example",
    "icon-private@showcase.example",
];

const SHEET: &str = "\
.wl{font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Ubuntu,sans-serif;\
color:#0F3A5C;line-height:1.55;max-width:600px;margin:0 auto;font-size:15px}\
.wl-hero{width:100%;height:auto;border-radius:20px}\
.wl-hero-light{display:block}.wl-hero-dark{display:none}\
.wl-eyebrow{margin:26px 0 4px;color:#D9822B;font-size:12px;font-weight:700;\
letter-spacing:.08em;text-transform:uppercase}\
.wl-title{margin:0 0 16px;color:#16598D;font-size:26px;line-height:1.25;font-weight:700}\
.wl-intro{margin:0 0 22px;color:#3B5568}\
.wl-card{display:flex;gap:16px;align-items:center;margin:0 0 12px;padding:16px 18px;\
border-radius:16px;background:#F3F7FA;border:1px solid #E3EBF1}\
.wl-icon{flex:none;width:52px;height:52px;border-radius:14px}\
.wl-card-title{margin:0 0 2px;color:#0F3A5C;font-weight:700;font-size:15px}\
.wl-card-text{margin:0;color:#4C6476;font-size:14px}\
.wl-sign{margin:24px 0 0;color:#3B5568}\
@media (prefers-color-scheme: dark){\
.wl{color:#E4ECF2}\
.wl-hero-light{display:none}.wl-hero-dark{display:block}\
.wl-eyebrow{color:#F6A24A}\
.wl-title{color:#8CCBF2}\
.wl-intro,.wl-sign{color:#B9C8D4}\
.wl-card{background:#232B33;border-color:#2F3A44}\
.wl-card-title{color:#E4ECF2}\
.wl-card-text{color:#A7B6C2}}";

/// The welcome mail's raw source in `text`'s language.
pub(super) fn mime(text: &WelcomeText) -> Vec<u8> {
    let mut source = String::from(
        "Content-Type: multipart/related; boundary=\"scwelcome\"; type=\"text/html\"\r\n\r\n\
         --scwelcome\r\nContent-Type: text/html; charset=utf-8\r\n\r\n",
    );
    source.push_str(&html(text));
    for part in &PARTS {
        source.push_str(&format!(
            "\r\n--scwelcome\r\nContent-Type: {}\r\nContent-Transfer-Encoding: base64\r\n\
             Content-ID: <{}>\r\nContent-Disposition: inline\r\n\r\n",
            part.media_type, part.cid
        ));
        let encoded = base64::engine::general_purpose::STANDARD.encode(part.bytes);
        for line in encoded.as_bytes().chunks(76) {
            source.push_str(std::str::from_utf8(line).expect("base64 is ASCII"));
            source.push_str("\r\n");
        }
    }
    source.push_str("--scwelcome--\r\n");
    source.into_bytes()
}

fn html(text: &WelcomeText) -> String {
    let mut cards = String::new();
    for ((title, sentence), icon) in text.features.iter().zip(ICONS) {
        cards.push_str(&format!(
            "<div class=\"wl-card\"><img class=\"wl-icon\" src=\"cid:{icon}\" width=\"52\" \
             height=\"52\" alt=\"\"><div><p class=\"wl-card-title\">{title}</p>\
             <p class=\"wl-card-text\">{sentence}</p></div></div>"
        ));
    }
    format!(
        "<style>{SHEET}</style><div class=\"wl\">\
         <img class=\"wl-hero wl-hero-light\" src=\"cid:hero-light@showcase.example\" width=\"600\" \
         alt=\"\"><img class=\"wl-hero wl-hero-dark\" src=\"cid:hero-dark@showcase.example\" \
         width=\"600\" alt=\"\">\
         <p class=\"wl-eyebrow\">{eyebrow}</p><h1 class=\"wl-title\">{title}</h1>\
         <p class=\"wl-intro\">{greeting}</p><p class=\"wl-intro\">{intro}</p>{cards}\
         <p class=\"wl-sign\">{sign_off}</p></div>",
        eyebrow = text.eyebrow,
        title = text.title,
        greeting = text.greeting,
        intro = text.intro,
        sign_off = text.sign_off,
    )
}
