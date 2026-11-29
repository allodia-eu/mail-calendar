//! The reply's message, written in the shared editor bundle hosted as the Settings signature editor
//! hosts it (`docs/automatic-replies.md` rule 8): the same [`SecureWebView`] gates, labels, scheme
//! and request channel, with the page's own placeholder.
//!
//! The editor is built once, with the first form, and stays in its place while the form around it
//! is drawn again, so a read never takes the caret or what is being written. It loads the core's
//! message when it is ready and again whenever the message's `seed` moves; it never loads one as
//! the person types. The bundle has no channel back to this host, so its change count is read
//! while it is on screen, and once it moves the HTML is sent as `SetMessage`; Save reads it once
//! more first, so nothing typed just before is left out.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use adw::prelude::*;
use gtk::{gio, glib};
use mailcal_bindings::{
    AutomaticRepliesIntent, AutomaticReplyBody, AutomaticReplyChange, AutomaticReplyMessage,
};
use serde_json::json;
use webkit6::prelude::WebViewExt;

use super::page::Send;
use crate::{
    l10n,
    ui::{
        composer_labels::editor_labels,
        composer_revision::EditorRevision,
        controls::{self, EditorArea},
        editor_paste,
        settings::{group_titled, signature_pictures},
        webview::SecureWebView,
    },
};

/// Whether a picture may go into the message, by the signature editor's button and paste and under
/// its rule. The one place the choice is made: an automatic reply carries none. The bundle is told
/// (`setComposerPicturesAllowed`), so it drops a picture in pasted markup, and the host swallows a
/// paste of pixels or files and offers no picker.
const PICTURES: bool = false;
/// The editor's height inside the page: room for its toolbar and a few paragraphs, past which it
/// scrolls on its own.
const HEIGHT: i32 = 280;
/// How often the change count is read while the editor is on screen.
const SAMPLE: Duration = Duration::from_millis(400);

/// The message's editor on the page.
pub(super) struct Message {
    web: SecureWebView,
    area: EditorArea,
    /// The part of the page it is drawn in.
    group: adw::PreferencesGroup,
    image: Option<gtk::Button>,
    send: Send,
    /// The bundle has parsed and been given its labels.
    ready: Cell<bool>,
    /// The seed last loaded.
    loaded: Cell<Option<u64>>,
    /// The message as last read.
    latest: RefCell<Option<AutomaticReplyMessage>>,
    /// Moves with each load, so an answer to a read begun before it is dropped.
    generation: Cell<u64>,
    revision: Cell<EditorRevision>,
    sampler: RefCell<Option<glib::SourceId>>,
}

impl Drop for Message {
    fn drop(&mut self) {
        if let Some(sampler) = self.sampler.take() {
            sampler.remove();
        }
    }
}

/// Whether an editor that last loaded `loaded` loads the message with `seed`.
pub(super) fn reloads(loaded: Option<u64>, seed: u64) -> bool {
    loaded != Some(seed)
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
    /// bundle in it. `window` parents the picture picker.
    pub(super) fn new(
        web: SecureWebView,
        load: impl FnOnce(&SecureWebView),
        window: &gtk::Window,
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
        let image = if PICTURES {
            Some(pictures(&web, &area, &group, window))
        } else {
            refuse_pictures(&web, &area);
            None
        };
        let message = Rc::new(Self {
            web,
            area,
            group,
            image,
            send,
            ready: Cell::new(false),
            loaded: Cell::new(None),
            latest: RefCell::new(None),
            generation: Cell::new(0),
            revision: Cell::new(EditorRevision::default()),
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
        if let Some(image) = &self.image {
            controls::hold_field(image, message.control);
        }
        self.latest.replace(Some(message.clone()));
        if self.ready.get() && reloads(self.loaded.get(), message.seed) {
            self.load();
        }
    }

    /// Sends what was written since the last read of the editor, then runs `then`: Save, which
    /// must write what was typed just before it.
    pub(super) fn flush(self: &Rc<Self>, then: impl FnOnce() + 'static) {
        if !self.ready.get() {
            then();
            return;
        }
        let generation = self.generation.get();
        let weak = Rc::downgrade(self);
        read_revision(self.web.widget(), move |count| {
            let (Some(message), Some(now)) = (weak.upgrade(), count) else {
                then();
                return;
            };
            let mut revision = message.revision.get();
            let moved = revision.changed(now) && generation == message.generation.get();
            message.revision.set(revision);
            if moved {
                message.send_written(generation, then);
            } else {
                then();
            }
        });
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
                 window.setComposerPicturesAllowed({PICTURES});{scheme}{announce}"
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
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        self.revision.set(EditorRevision::Seeding);
        self.loaded.set(Some(message.seed));
        let script = load_script(&message.body, l10n::automatic_replies_message_placeholder());
        let view = self.web.widget();
        view.evaluate_javascript(&script, None, None, None::<&gio::Cancellable>, |_| {});
        // Answered after the load: WebKit answers scripts in the order they were sent.
        let weak = Rc::downgrade(self);
        read_revision(view, move |count| {
            if let Some(message) = weak.upgrade()
                && message.generation.get() == generation
            {
                message.revision.set(EditorRevision::seeded(count));
            }
        });
    }

    /// Reads the editor's HTML and sends it, unless another load came first; then runs `then`.
    fn send_written(self: &Rc<Self>, generation: u64, then: impl FnOnce() + 'static) {
        let weak = Rc::downgrade(self);
        self.web.widget().evaluate_javascript(
            "window.signatureBody()",
            None,
            None,
            None::<&gio::Cancellable>,
            move |result| {
                let html = result.ok().and_then(|value| written_html(&value.to_str()));
                if let (Some(message), Some(html)) = (weak.upgrade(), html)
                    && message.generation.get() == generation
                {
                    (message.send)(AutomaticRepliesIntent::Change {
                        change: AutomaticReplyChange::SetMessage { html },
                    });
                }
                then();
            },
        );
    }
}

/// The signature editor's Insert image button and paste answer on the message's editor, with the
/// line that says why a picture did not go in.
fn pictures(
    web: &SecureWebView,
    area: &EditorArea,
    group: &adw::PreferencesGroup,
    window: &gtk::Window,
) -> gtk::Button {
    let error = super::super::per_account::wrapped("");
    error.add_css_class("error");
    error.set_visible(false);
    let add = gtk::Button::with_label(l10n::settings_signatures_insert_image());
    add.set_halign(gtk::Align::Start);
    add.set_margin_top(6);
    add.set_widget_name("automatic-replies-insert-image");
    signature_pictures::connect_image_picker(&add, web.widget(), &error, window);
    // On the frame around the view, never on the view itself, for the reason
    // `editor_paste::install` states.
    let paste = signature_pictures::paste_answer(web.widget(), &error);
    editor_paste::install(area.frame(), web.widget(), paste.clone());
    web.set_paste_handler(paste);
    group.add(&add);
    group.add(&error);
    add
}

/// Takes the editor's paste of pixels or files and puts nothing in, so a picture reaches the
/// message by neither; formatted and plain text paste as in any editor.
fn refuse_pictures(web: &SecureWebView, area: &EditorArea) {
    let refuse = editor_paste::PasteAnswer {
        picture: Rc::new(|_| {}),
        files: Rc::new(|_| true),
    };
    // On the frame around the view, for the reason `editor_paste::install` states.
    editor_paste::install(area.frame(), web.widget(), refuse.clone());
    web.set_paste_handler(refuse);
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

    use super::{load_script, reloads, written_html};

    /// Loaded when the editor is first ready, and again only where the core moved the seed.
    #[test]
    fn the_editor_loads_only_a_seed_it_has_not_loaded() {
        assert!(reloads(None, 1), "ready, nothing loaded yet");
        assert!(!reloads(Some(1), 1), "the person typing moves no seed");
        assert!(
            reloads(Some(1), 2),
            "another account, Discard, or other words read"
        );
    }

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
