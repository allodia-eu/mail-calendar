//! A glyph an avatar shows in place of initials (a room, a person with no name) is drawn in the
//! initials' colour, black or white against the circle, not in the window's text colour, which can
//! be dark on a dark circle.

use adw::prelude::*;

const ON_LIGHT: &str = "mailcal-avatar-glyph-black";
const ON_DARK: &str = "mailcal-avatar-glyph-white";

/// Colours `glyph` with `text`, the swatch's `#rrggbb` text colour, which is black or white.
pub(super) fn tint(glyph: &gtk::Image, text: &str) {
    install();
    let (wanted, other) = if text.eq_ignore_ascii_case("#000000") {
        (ON_LIGHT, ON_DARK)
    } else {
        (ON_DARK, ON_LIGHT)
    };
    if !glyph.has_css_class(wanted) {
        glyph.remove_css_class(other);
        glyph.add_css_class(wanted);
    }
}

fn install() {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&format!(
            ".{ON_LIGHT} {{ color: #000000; }} .{ON_DARK} {{ color: #ffffff; }}"
        ));
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn a_glyph_takes_the_swatch_text_colour() {
        let glyph = gtk::Image::new();
        tint(&glyph, "#FFFFFF");
        assert!(glyph.has_css_class(ON_DARK));
        tint(&glyph, "#000000");
        assert!(glyph.has_css_class(ON_LIGHT));
        assert!(!glyph.has_css_class(ON_DARK), "one colour at a time");
    }
}
