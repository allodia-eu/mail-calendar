//! The reply's message, written in the shared editor bundle hosted as the Settings signature editor
//! hosts it (`docs/automatic-replies.md` rule 8): the same [`SecureWebView`] gates, labels, scheme
//! and request channel, with the page's own placeholder. It takes no picture: the bundle is told so
//! (`setComposerPicturesAllowed`), and a paste of pixels or files pastes the clipboard's text.
//!
//! The editor is built once, with the first form, and stays in its place while the form around it
//! is drawn again, so a read never takes the caret or what is being written. It loads the core's
//! message when it is ready and again whenever the message's `seed` moves; it never loads one as
//! the person types. The bundle has no channel back to this host, so its change count is read
//! while it is on screen, and once it moves the HTML is sent as `SetMessage`. Save, Discard and
//! another account wait for one more read and every read before it ([`Sync`]).
//!
//! What is typed within one read of the editor ([`SAMPLE`]) of the server's words changing (the
//! reply read again with other words, which moves the seed) is lost: the load replaces it.

use std::{cell::RefCell, rc::Rc, time::Duration};

use adw::prelude::*;
use gtk::{gio, glib};
use mailcal_bindings::{
    AutomaticRepliesIntent, AutomaticReplyBody, AutomaticReplyChange, AutomaticReplyMessage,
};
use serde_json::json;
use webkit6::prelude::WebViewExt;

use super::{page::Send, sync::Sync};
use crate::{
    l10n,
    ui::{
        composer_labels::editor_labels,
        controls::{self, EditorArea},
        editor_paste,
        settings::group_titled,
        webview::SecureWebView,
    },
};

/// The editor's height inside the page: room for its toolbar and a few paragraphs, past which it
/// scrolls on its own.
const HEIGHT: i32 = 280;
/// How often the change count is read while the editor is on screen.
const SAMPLE: Duration = Duration::from_millis(400);

/// What waits on the editor's reads.
type Then = Box<dyn FnOnce()>;

/// The message's editor on the page.
pub(super) struct Message {
    web: SecureWebView,
    area: EditorArea,
    /// The part of the page it is drawn in.
    group: adw::PreferencesGroup,
    send: Send,
    /// The bundle has parsed and been given its labels.
    ready: std::cell::Cell<bool>,
    /// The message as last read.
    latest: RefCell<Option<AutomaticReplyMessage>>,
    sync: RefCell<Sync<Then>>,
    sampler: RefCell<Option<glib::SourceId>>,
}

impl Drop for Message {
    fn drop(&mut self) {
        if let Some(sampler) = self.sampler.take() {
            sampler.remove();
        }
    }
}

/// The script that loads `body` into the editor with `placeholder`: HTML as a signature's body, or
/// text into an empty one, which is what carries the placeholder.
pub(super) fn load_script(body: &AutomaticReplyBody, placeholder: &str) -> String {
    let placeholder = json!(placeholder).to_string();
    match body {
        AutomaticReplyBody::Html { html } => {
            format!("window.setSignatureBody({}, {placeholder});", json!(html))
        }
        AutomaticReplyBody::Text { text } => format!(
            "window.setSignatureBody(\"\", {placeholder});window.setPlainText({});",
            json!(text)
        ),
    }
}

/// The HTML `window.signatureBody()` hands back.
pub(super) fn written_html(json: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    Some(value.get("body_html")?.as_str()?.to_owned())
}

impl Message {
    /// Builds the editor over `web`, its gates and request channel installed; `load` puts the
    /// bundle in it.
    pub(super) fn new(
        web: SecureWebView,
        load: impl FnOnce(&SecureWebView),
        send: Send,
    ) -> Rc<Self> {
        let group = group_titled(l10n::automatic_replies_message());
        let area = EditorArea::new(web.widget(), HEIGHT);
        area.frame().set_widget_name("automatic-replies-message");
        area.frame()
            .update_property(&[gtk::accessible::Property::Label(
                l10n::automatic_replies_message(),
            )]);
        group.add(area.area());
        paste_text_for_pictures(&web, &area);
        let message = Rc::new(Self {
            web,
            area,
            group,
            send,
            ready: std::cell::Cell::new(false),
            latest: RefCell::new(None),
            sync: RefCell::new(Sync::default()),
            sampler: RefCell::new(None),
        });
        message.watch();
        load(&message.web);
        message
    }

    pub(super) fn widget(&self) -> &adw::PreferencesGroup {
        &self.group
    }

    /// Follows a read of the message: its hold, and a load where its seed moved.
    pub(super) fn follow(self: &Rc<Self>, message: &AutomaticReplyMessage) {
        self.area.hold(message.control);
        self.latest.replace(Some(message.clone()));
        if self.ready.get() && self.sync.borrow().reloads(message.seed) {
            self.load();
        }
    }

    /// Sends what was written since the last read of the editor, then runs `then` once this read
    /// and every one before it have ended: Save, which must write what was typed just before it.
    pub(super) fn flush(self: &Rc<Self>, then: impl FnOnce() + 'static) {
        let read = self.sync.borrow_mut().begin(Box::new(then));
        if !self.ready.get() {
            self.end();
            return;
        }
        let weak = Rc::downgrade(self);
        read_revision(self.web.widget(), move |count| {
            let Some(message) = weak.upgrade() else {
                return;
            };
            if message.sync.borrow_mut().counted(read, count) {
                message.send_written(read);
            } else {
                message.end();
            }
        });
    }

    /// Ends a read, and runs what waited on it once no read is left.
    fn end(&self) {
        let waiting = self.sync.borrow_mut().end();
        for then in waiting {
            then();
        }
    }

    /// Loads the bundle's labels once it has parsed, the message after them; reads the change
    /// count while on screen; holds a redraw of the window while the caret is in it.
    fn watch(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.web.connect_finished(move |view| {
            let Some(message) = weak.upgrade() else {
                return;
            };
            let labels = editor_labels();
            let scheme = crate::ui::composer_scheme::current_script();
            let announce = crate::ui::composer_host::announce_script();
            let script = format!(
                "window.setComposerLabels({labels});\
                 window.setComposerPicturesAllowed(false);{scheme}{announce}"
            );
            view.evaluate_javascript(&script, None, None, None::<&gio::Cancellable>, |_| {});
            message.ready.set(true);
            message.load();
        });
        let frame = self.area.frame();
        let weak = Rc::downgrade(self);
        frame.connect_map(move |_| {
            if let Some(message) = weak.upgrade() {
                message.sample();
            }
        });
        let weak = Rc::downgrade(self);
        frame.connect_unmap(move |_| {
            if let Some(message) = weak.upgrade() {
                if let Some(sampler) = message.sampler.take() {
                    sampler.remove();
                }
                message.flush(|| {});
            }
        });
        // A field that sends itself, unsent while the caret is in it: the window waits with a
        // redraw that would rebuild the page under it (`super::super::redraw::typing`).
        controls::form_unsent(frame, false);
        let focus = gtk::EventControllerFocus::new();
        let entered = frame.downgrade();
        focus.connect_enter(move |_| {
            if let Some(frame) = entered.upgrade() {
                controls::form_unsent(&frame, true);
            }
        });
        let (left, weak) = (frame.downgrade(), Rc::downgrade(self));
        focus.connect_leave(move |_| {
            let (Some(frame), Some(message)) = (left.upgrade(), weak.upgrade()) else {
                return;
            };
            message.flush(move || controls::form_unsent(&frame, false));
        });
        frame.add_controller(focus);
    }

    /// Reads the change count every [`SAMPLE`] while the editor is on screen.
    fn sample(self: &Rc<Self>) {
        if let Some(sampler) = self.sampler.take() {
            sampler.remove();
        }
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local(SAMPLE, move || {
            let Some(message) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            message.flush(|| {});
            glib::ControlFlow::Continue
        });
        self.sampler.replace(Some(source));
    }

    /// Loads the message as last read, and notes the change count it leaves as the baseline.
    fn load(self: &Rc<Self>) {
        let Some(message) = self.latest.borrow().clone() else {
            return;
        };
        let load = self.sync.borrow_mut().load(message.seed);
        let script = load_script(&message.body, l10n::automatic_replies_message_placeholder());
        let view = self.web.widget();
        view.evaluate_javascript(&script, None, None, None::<&gio::Cancellable>, |_| {});
        // Answered after the load: WebKit answers scripts in the order they were sent.
        let weak = Rc::downgrade(self);
        read_revision(view, move |count| {
            if let Some(message) = weak.upgrade() {
                message.sync.borrow_mut().seeded(load, count);
            }
        });
    }

    /// Reads the editor's HTML and sends it, unless another load came first; then ends `read`.
    fn send_written(self: &Rc<Self>, read: super::sync::Read) {
        let weak = Rc::downgrade(self);
        self.web.widget().evaluate_javascript(
            "window.signatureBody()",
            None,
            None,
            None::<&gio::Cancellable>,
            move |result| {
                let Some(message) = weak.upgrade() else {
                    return;
                };
                let html = result.ok().and_then(|value| written_html(&value.to_str()));
                let seed = message.sync.borrow().written(read);
                if let (Some(html), Some(seed)) = (html, seed) {
                    (message.send)(AutomaticRepliesIntent::Change {
                        change: AutomaticReplyChange::SetMessage { html, seed },
                    });
                }
                message.end();
            },
        );
    }
}

/// Pastes the clipboard's text where it holds a picture or files, as the bundle does on a host
/// that hands it the clipboard: a picture gives way to the text beside it, and nothing else goes
/// in. Formatted text pastes as in any editor.
fn paste_text_for_pictures(web: &SecureWebView, area: &EditorArea) {
    let (picture, files) = (web.widget().downgrade(), web.widget().downgrade());
    let as_text = |view: &glib::WeakRef<webkit6::WebView>| {
        if let Some(view) = view.upgrade() {
            view.execute_editing_command(webkit6::EDITING_COMMAND_PASTE_AS_PLAIN_TEXT);
        }
    };
    let answer = editor_paste::PasteAnswer {
        picture: Rc::new(move |_| as_text(&picture)),
        files: Rc::new(move |_| {
            as_text(&files);
            true
        }),
    };
    // On the frame around the view, for the reason `editor_paste::install` states.
    editor_paste::install(area.frame(), web.widget(), answer.clone());
    web.set_paste_handler(answer);
}

/// Asks the editor for its change count; `None` when it did not answer with one.
fn read_revision(view: &webkit6::WebView, then: impl FnOnce(Option<i32>) + 'static) {
    view.evaluate_javascript(
        "window.composerRevision()",
        None,
        None,
        None::<&gio::Cancellable>,
        move |result| {
            then(
                result
                    .ok()
                    .and_then(|value| value.to_str().trim().parse::<i32>().ok()),
            );
        },
    );
}

#[cfg(test)]
mod tests {
    use mailcal_bindings::AutomaticReplyBody;

    use super::{load_script, written_html};

    #[test]
    fn html_loads_as_the_body_and_text_into_an_empty_one() {
        let html = AutomaticReplyBody::Html {
            html: "<p>Away \"till\" Monday</p>".to_owned(),
        };
        assert_eq!(
            load_script(&html, "Write"),
            r#"window.setSignatureBody("<p>Away \"till\" Monday</p>", "Write");"#
        );
        let text = AutomaticReplyBody::Text {
            text: "Away\nBack Monday".to_owned(),
        };
        assert_eq!(
            load_script(&text, "Write"),
            r#"window.setSignatureBody("", "Write");window.setPlainText("Away\nBack Monday");"#
        );
    }

    #[test]
    fn the_html_written_is_read_from_the_bundle_answer() {
        assert_eq!(
            written_html(r#"{"body_html":"<p>Hi</p>","body_plain":"Hi"}"#).as_deref(),
            Some("<p>Hi</p>")
        );
        assert_eq!(written_html("undefined"), None, "not parsed yet");
        assert_eq!(written_html(r#"{"body_plain":"Hi"}"#), None);
    }
}
