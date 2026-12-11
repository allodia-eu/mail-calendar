//! An event's notes in the editor window, written in the shared editor bundle hosted as the
//! Automatic replies page hosts it: the same `SecureWebView` gates, labels, scheme and request
//! channel. It runs in its plain-text mode, because an event's description is stored as text: no
//! formatting toolbar, no formatting chord, a paste of text only, and no picture.
//!
//! The bundle has no channel back to this host, so the text is read when the window needs it: at
//! Save, and at Discard to know whether anything would be lost.

use std::{cell::Cell, rc::Rc, sync::Arc};

use adw::prelude::*;
use gtk::{accessible::Property as AccessibleProperty, gio};
use mailcal_bindings::MailcalApp;
use serde_json::json;
use webkit6::prelude::WebViewExt;

use crate::{
    l10n,
    ui::{
        AppInput,
        composer::EDITOR_HTML,
        composer_host,
        composer_labels::editor_labels,
        composer_scheme,
        webview::{DocumentKind, SecureWebView},
    },
};

/// The notes' editor in the window.
pub(super) struct Notes {
    web: SecureWebView,
    frame: gtk::Frame,
    ready: Rc<Cell<bool>>,
    /// The text the editor was given, which is the answer while it has not loaded.
    seed: String,
}

/// The script that loads `text` into an empty editor carrying the notes' placeholder. No notes
/// load nothing: the editor's empty line would hide the placeholder.
pub(super) fn load_script(text: &str) -> String {
    let notes = if text.is_empty() {
        String::new()
    } else {
        format!("window.setPlainText({});", json!(text))
    };
    format!(
        "window.setComposerPlainText(true);window.setSignatureBody(\"\", {});{notes}",
        json!(l10n::event_notes_placeholder()),
    )
}

impl Notes {
    pub(super) fn new(
        sender: relm4::Sender<AppInput>,
        app: Option<Arc<MailcalApp>>,
        text: &str,
    ) -> Rc<Self> {
        let web = SecureWebView::new(DocumentKind::Composer, sender);
        composer_host::install(web.widget(), None, None, app);
        composer_scheme::follow(web.widget());
        let frame = gtk::Frame::new(None);
        frame.set_child(Some(web.widget()));
        frame.set_vexpand(true);
        frame.set_size_request(-1, 160);
        frame.set_widget_name("event-notes");
        frame.update_property(&[AccessibleProperty::Label(l10n::event_notes())]);
        let notes = Rc::new(Self {
            web,
            frame,
            ready: Rc::new(Cell::new(false)),
            seed: text.to_owned(),
        });
        let (ready, seed) = (Rc::clone(&notes.ready), notes.seed.clone());
        notes.web.connect_finished(move |view| {
            let script = format!(
                "window.setComposerLabels({});window.setComposerPicturesAllowed(false);{}{}{}",
                editor_labels(),
                composer_scheme::current_script(),
                composer_host::announce_script(),
                load_script(&seed),
            );
            view.evaluate_javascript(&script, None, None, None::<&gio::Cancellable>, |_| {});
            ready.set(true);
        });
        notes
            .web
            .load_editor(EDITOR_HTML, &composer_scheme::preload());
        notes
    }

    pub(super) const fn widget(&self) -> &gtk::Frame {
        &self.frame
    }

    /// Hands the notes as written to `then`: the editor's text once it has loaded, the text it was
    /// given before that.
    pub(super) fn read(&self, then: impl FnOnce(String) + 'static) {
        if !self.ready.get() {
            then(self.seed.clone());
            return;
        }
        let seed = self.seed.clone();
        self.web.widget().evaluate_javascript(
            "window.composerPlainText()",
            None,
            None,
            None::<&gio::Cancellable>,
            move |result| {
                let text = result.map_or_else(|_| seed.clone(), |value| value.to_str().to_string());
                // The editor ends its text with a line break of its own; notes that only gained
                // one are the notes it was given, and Discard has nothing to ask about.
                if same_notes(&text, &seed) {
                    then(seed);
                } else {
                    then(text);
                }
            },
        );
    }
}

/// Whether the editor's text is the notes it was given: the editor writes `\n` line breaks and ends
/// with one of its own, which is not an edit.
fn same_notes(text: &str, seed: &str) -> bool {
    let plain = |value: &str| value.replace("\r\n", "\n").trim_end().to_owned();
    plain(text) == plain(seed)
}

#[cfg(test)]
mod tests {
    use super::{load_script, same_notes};

    #[test]
    fn notes_that_only_gained_a_line_break_are_unchanged() {
        assert!(same_notes("Room 4\n", "Room 4"));
        assert!(same_notes("Line one\nline two", "Line one\r\nline two"));
        assert!(!same_notes("Room 5", "Room 4"));
    }

    #[test]
    fn no_notes_leave_the_placeholder_showing() {
        assert!(!load_script("").contains("setPlainText"));
    }

    #[test]
    fn the_notes_load_as_text_into_the_plain_editor() {
        assert_eq!(
            load_script("Bring the minutes\n\nRoom 4"),
            r#"window.setComposerPlainText(true);window.setSignatureBody("", "Add notes");window.setPlainText("Bring the minutes\n\nRoom 4");"#
        );
    }
}
