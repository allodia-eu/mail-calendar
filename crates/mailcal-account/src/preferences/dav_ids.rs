//! Calendar ids stored by an earlier release, moved to the engine's spelling of DAV ids.
//!
//! The engine names a CalDAV calendar by one spelling of its href (`DavHref`). An earlier engine
//! kept whichever spelling the server listed (Stalwart writes the account's `@` as `%40`), so a
//! choice stored under it would name no calendar. An id that is not an href (Graph, Google,
//! JMAP) is refused by `DavHref::respell` and kept as it is.

use std::{collections::BTreeMap, io, path::Path};

use engine_core::dav_href::DavHref;

use super::{Preferences, load_preferences, save_preferences};

fn respelled(id: &str) -> String {
    DavHref::respell(id).unwrap_or_else(|_| id.to_owned())
}

impl Preferences {
    /// Moves every calendar id held here to the engine's spelling, and says whether one moved.
    /// Two spellings of one calendar become one entry: the one already in the engine's
    /// spelling, else the first.
    pub fn respell_dav_ids(&mut self) -> bool {
        let mut changed = false;
        for calendars in self.calendars.values_mut() {
            let (current, earlier): (Vec<_>, Vec<_>) = std::mem::take(calendars)
                .into_iter()
                .partition(|(id, _)| respelled(id) == *id);
            let mut moved = BTreeMap::new();
            for (id, prefs) in current.into_iter().chain(earlier) {
                let id_now = respelled(&id);
                changed |= id_now != id;
                moved.entry(id_now).or_insert(prefs);
            }
            *calendars = moved;
        }
        if let Some(default) = &mut self.default_calendar {
            let id_now = respelled(&default.calendar);
            if id_now != default.calendar {
                default.calendar = id_now;
                changed = true;
            }
        }
        changed
    }
}

/// Moves the calendar ids in the preferences file at `path` to the engine's spelling, and says
/// whether one moved. The file is written only then.
///
/// # Errors
///
/// Returns an [`io::Error`] when the file had to be written and could not be.
pub fn respell_stored_dav_ids(path: impl AsRef<Path>) -> io::Result<bool> {
    let mut prefs = load_preferences(&path);
    if !prefs.respell_dav_ids() {
        return Ok(false);
    }
    save_preferences(path, &prefs).map(|()| true)
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, fs};

    use super::*;
    use crate::{CalendarPrefs, DefaultCalendar};

    const STALWART: &str = "/dav/cal/alice%40example.test/a%2bb/";
    const STALWART_NOW: &str = "/dav/cal/alice@example.test/a%2Bb/";
    const JMAP: &str = "b";
    const GOOGLE: &str = "en.dutch#holiday@group.v.calendar.google.com";

    fn shown(color: &str) -> CalendarPrefs {
        CalendarPrefs {
            visible: true,
            color: Some(color.to_owned()),
        }
    }

    fn stored(calendars: &[(&str, &str, &str)], default: (&str, &str)) -> Preferences {
        let mut prefs = Preferences::default();
        for (account, id, color) in calendars {
            prefs
                .calendars
                .entry((*account).to_owned())
                .or_default()
                .insert((*id).to_owned(), shown(color));
        }
        prefs.default_calendar = Some(DefaultCalendar {
            account: default.0.to_owned(),
            calendar: default.1.to_owned(),
        });
        prefs
    }

    #[test]
    fn a_dav_calendar_is_held_under_the_engines_spelling_and_other_ids_stay() {
        let mut prefs = stored(
            &[
                ("dav", STALWART, "#3f8f55"),
                ("jmap", JMAP, "#aa0000"),
                ("google", GOOGLE, "#0000aa"),
            ],
            ("dav", STALWART),
        );
        assert!(prefs.respell_dav_ids());
        assert_eq!(
            prefs.calendars["dav"],
            BTreeMap::from([(STALWART_NOW.to_owned(), shown("#3f8f55"))])
        );
        assert!(prefs.calendars["jmap"].contains_key(JMAP));
        assert!(prefs.calendars["google"].contains_key(GOOGLE));
        assert_eq!(
            prefs.default_calendar.as_ref().unwrap().calendar,
            STALWART_NOW
        );

        let once = prefs.clone();
        assert!(!prefs.respell_dav_ids(), "respelled once");
        assert_eq!(prefs, once);
    }

    #[test]
    fn two_spellings_of_one_calendar_keep_the_entry_already_in_the_engines_spelling() {
        let lower = "/dav/cal/alice@example.test/a%2bb/";
        let mut prefs = stored(
            &[
                ("dav", STALWART, "#111111"),
                ("dav", STALWART_NOW, "#222222"),
                ("dav", lower, "#333333"),
            ],
            ("dav", lower),
        );
        assert!(prefs.respell_dav_ids());
        assert_eq!(
            prefs.calendars["dav"],
            BTreeMap::from([(STALWART_NOW.to_owned(), shown("#222222"))])
        );

        let mut earlier = stored(
            &[("dav", lower, "#333333"), ("dav", STALWART, "#111111")],
            ("dav", JMAP),
        );
        earlier.respell_dav_ids();
        assert_eq!(
            earlier.calendars["dav"],
            BTreeMap::from([(STALWART_NOW.to_owned(), shown("#111111"))]),
            "the first"
        );
    }

    #[test]
    fn the_file_is_written_only_when_an_id_moved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.toml");
        let untouched = "# kept as written\ndisplay_timezone = \"Europe/Amsterdam\"\n";
        fs::write(&path, untouched).unwrap();
        assert!(!respell_stored_dav_ids(&path).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), untouched);

        save_preferences(
            &path,
            &stored(&[("dav", STALWART, "#3f8f55")], ("dav", STALWART)),
        )
        .unwrap();
        assert!(respell_stored_dav_ids(&path).unwrap());
        let stored = load_preferences(&path);
        assert!(stored.calendars["dav"].contains_key(STALWART_NOW));
        assert_eq!(stored.default_calendar.unwrap().calendar, STALWART_NOW);
    }
}
