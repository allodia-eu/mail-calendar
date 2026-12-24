//! A label's colour in both themes, for the colours a server states and for none at all.
//!
//! A label's colour is the account's own data (Gmail's background and text pair, Outlook's preset
//! RGB), so unlike a calendar's it is **not** snapped to the palette: the server's background is
//! the light fill as given. Its dark variant is derived here, so no client works one out.

use super::{Rgb, Swatch, contrast, mix, readable_on};

/// The fill and label colour of a label coloured `background`, in a light and a dark theme.
///
/// Light: `background` as given, with the server's `text` where it clears 4.5:1 against it, else
/// black or white. Dark: the fill sunk a third of the way to black, as a calendar's is, with
/// whichever of black and white reads better on it (the server's text was chosen for the light
/// fill).
#[must_use]
pub fn stated_swatches(background: Rgb, text: Option<Rgb>) -> (Swatch, Swatch) {
    let light_text = text
        .filter(|text| contrast(*text, background) >= 4.5)
        .unwrap_or_else(|| readable_on(background));
    let dark_bg = mix(background, Rgb::BLACK, 34);
    (
        Swatch {
            background: background.to_hex(),
            text: light_text.to_hex(),
            border: mix(background, Rgb::BLACK, 20).to_hex(),
        },
        Swatch {
            background: dark_bg.to_hex(),
            text: readable_on(dark_bg).to_hex(),
            border: mix(dark_bg, Rgb::WHITE, 20).to_hex(),
        },
    )
}

/// The look of a label with no colour: a light grey chip in a light theme, a dark grey one in a
/// dark theme.
#[must_use]
pub fn neutral_swatches() -> (Swatch, Swatch) {
    let grey = |value: u8| Rgb {
        r: value,
        g: value,
        b: value,
    };
    let make = |background: Rgb, border: Rgb| Swatch {
        background: background.to_hex(),
        text: readable_on(background).to_hex(),
        border: border.to_hex(),
    };
    (make(grey(0xe5), grey(0xc7)), make(grey(0x3a), grey(0x5c)))
}
