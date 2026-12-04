//! The faces of the showcase's people: one portrait per person the dataset writes to or from,
//! served by [`crate::showcase_contacts`] as each card's photo.
//!
//! Without them every row is a monogram, which is the right picture of a mailbox whose senders no
//! address book knows, and the wrong one of the app. The portraits are Unsplash photographs under
//! the Unsplash License (`LICENSES/LicenseRef-Unsplash.txt`, credits in `REUSE.toml`), cropped to
//! 192 pixels square with their metadata stripped.

/// A person's portrait: the address their cards carry, and the JPEG drawn for it.
pub(crate) struct Portrait {
    pub(crate) email: &'static str,
    /// Names the picture, so the engine's cache can tell two portraits apart.
    pub(crate) slug: &'static str,
    pub(crate) jpeg: &'static [u8],
}

macro_rules! portrait {
    ($email:literal, $slug:literal) => {
        Portrait {
            email: $email,
            slug: $slug,
            jpeg: include_bytes!(concat!("../assets/showcase/people/", $slug, ".jpg")),
        }
    };
}

/// Every portrait in the dataset.
pub(crate) const PORTRAITS: &[Portrait] = &[
    portrait!("sofia.ruiz@northwind.example", "sofia-ruiz"),
    portrait!("tom.devries@northwind.example", "tom-de-vries"),
    portrait!("amara.mensah@northwind.example", "amara-mensah"),
    portrait!("daniel.owusu@northwind.example", "daniel-owusu"),
    portrait!("iris.jansen@example.eu", "iris-jansen"),
    portrait!("ahmed.elamrani@example.eu", "ahmed-el-amrani"),
    portrait!("sofie@example.eu", "sofie-vermeulen"),
    portrait!("t.bakker@example.eu", "thomas-bakker"),
    portrait!("lena.novak@example.eu", "lena-novak"),
    portrait!("pieter.degroot@example.eu", "pieter-de-groot"),
];

/// The portrait of whoever `email` names, if the dataset has one.
pub(crate) fn portrait(email: &str) -> Option<&'static Portrait> {
    PORTRAITS
        .iter()
        .find(|portrait| portrait.email.eq_ignore_ascii_case(email))
}

#[cfg(test)]
mod tests {
    use super::PORTRAITS;

    /// The core hands a client only PNG, JPEG, GIF or WebP, by magic bytes, and nothing over
    /// 2 MB (`docs/avatars.md`); a portrait that failed either would draw as a monogram.
    #[test]
    fn every_portrait_is_a_small_jpeg() {
        for portrait in PORTRAITS {
            assert!(
                portrait.jpeg.starts_with(&[0xFF, 0xD8, 0xFF]),
                "{}",
                portrait.slug
            );
            assert!(portrait.jpeg.len() < 64 * 1024, "{}", portrait.slug);
        }
    }
}
