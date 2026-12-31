//! Whether the list feed runs, chosen when the core starts.

/// What the list feed does in this run of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListFeedMode {
    /// Nothing: no watcher, no reads.
    #[default]
    Off,
    /// It follows the list on screen, is compared with it, and is thrown away.
    Shadow,
    /// A host reads its list from it ([`App::list_feed_next`](crate::App::list_feed_next)), and a
    /// selection archived in a list it feeds goes through it.
    Drawn,
}

/// The environment variable that names the mode (`docs/debugging.md`).
const NAME: &str = "MAILCAL_LIST_FEED";

impl ListFeedMode {
    /// The mode the environment names. Always [`Off`](Self::Off) in a core that ships.
    pub(super) fn chosen() -> Self {
        let named = std::env::var(NAME).ok();
        let mode = Self::named(named.as_deref(), mailcal_account::DEVELOPMENT_CORE);
        if mode != Self::Off {
            log::warn!("mail list feed: running as {mode:?}, because {NAME} asks for it");
        }
        mode
    }

    fn named(name: Option<&str>, development: bool) -> Self {
        match name {
            Some("shadow") if development => Self::Shadow,
            Some("drawn") if development => Self::Drawn,
            _ => Self::Off,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ListFeedMode::{self, Drawn, Off, Shadow};

    #[test]
    fn only_a_development_core_honours_the_switch() {
        for (name, development) in [
            (Some("off"), Off),
            (Some("shadow"), Shadow),
            (Some("drawn"), Drawn),
            (Some("Drawn "), Off),
            (None, Off),
        ] {
            assert_eq!(ListFeedMode::named(name, true), development);
            assert_eq!(ListFeedMode::named(name, false), Off, "a core that ships");
        }
    }
}
