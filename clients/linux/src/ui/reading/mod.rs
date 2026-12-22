//! The Linux reading view: headers, hardened HTML, remote-content choice, and attachments.
//!
//! **One view, two hosts.** It is the third pane beside the message list, and it is the whole of a
//! detached reading window (`docs/reading-window.md`). What differs is where the body comes from
//! and which reader the action row names, both carried by [`ReadingSource`]; nothing else here
//! knows which host it is in, which is what keeps a window from drifting away from the pane it was
//! opened out of.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

use adw::prelude::*;
use mailcal_bindings::{CalendarWriteStatus, MailcalApp, MessageScheme, ReadingSnapshot};

pub(crate) mod attachments;
pub(crate) mod canvas;
mod document;
mod header;
mod importance;
mod labels;
mod overflow;
mod people;
mod print;
pub(super) mod scheme;

use self::{
    canvas as reading_canvas,
    header::ActionRow,
    overflow::{ExportName, export_name_for},
    people::{PeopleLine, Piece},
    print::{MessagePrint, PrintSource},
};
use super::{
    AppInput,
    avatar::{AvatarData, Slot as AvatarSlot},
    invitation::InvitationCardView,
    mail_actions::ActionKind,
    model::ReadingState,
    reader::ReadingSource,
    timestamps,
    webview::{DocumentKind, SecureWebView},
};
use crate::l10n;

/// The reading spinner's side, in pixels, centred in the body area whatever its size.
const LOADING_SPINNER_SIZE: i32 = 32;

/// What the invitation card needs from the rest of the app to localise a meeting's times, and what
/// its respond row reports.
///
/// One struct rather than four parameters because these facts travel together; the clock is the
/// *setting*, never the locale's default, so mail and calendar cannot disagree about whether it is
/// 14:05 or 2:05 PM (`docs/timestamps.md`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct InvitationClock<'a> {
    pub(crate) zone: &'a str,
    pub(crate) use_24_hour: bool,
    pub(crate) write_status: CalendarWriteStatus,
    /// Which reading snapshot this is. Every model change re-renders the pane, and rebuilding the
    /// card on a *write-status* change would take a half-typed note to the organiser away
    /// mid-sentence; so the card is rebuilt only when the core published a new snapshot, and
    /// every other render moves the respond row and restates the times alone.
    pub(crate) generation: u64,
}

pub(crate) struct ReadingPane {
    root: gtk::Box,
    subject: gtk::Label,
    avatar: AvatarSlot,
    from: Rc<PeopleLine>,
    recipients: [Rc<PeopleLine>; 3],
    date: gtk::Label,
    actions: [gtk::Button; 6],
    /// The file name the overflow menu's export offers; rewritten on every render, because the
    /// menu outlives the message it acts on ([`overflow::ExportName`]).
    export_name: ExportName,
    /// What the overflow menu's Print prints, rewritten on every render like
    /// [`Self::export_name`], and the item, which is pressable only while there is a body to
    /// print.
    print_source: PrintSource,
    print_item: gtk::Button,
    rule_item: gtk::Button,
    labels_item: gtk::Button,
    /// The labels the open message carries, under its date.
    chips: labels::HeaderLabels,
    export_item: gtk::Button,
    scheme_toggle: gtk::Button,
    /// The page the open message is drawn on, decided at the top of each render.
    scheme: Cell<MessageScheme>,
    /// What the web view shows, so a render rebuilds the document only when it moved.
    body_shown: document::ShownBody,
    remote_banner: adw::Banner,
    importance_banner: adw::Banner,
    /// The meeting-invitation card, above the body. Whether there is one at all is the core's
    /// two-condition RSVP gate (`docs/invitations.md`), so a published `.ics` produces none here
    /// and keeps its attachment chip instead.
    invitation: InvitationCardView,
    /// Which snapshot the drawn card belongs to: see [`InvitationClock::generation`].
    invitation_generation: Cell<Option<u64>>,
    body_stack: gtk::Stack,
    spinner: gtk::Spinner,
    plain: gtk::Label,
    /// The text `plain` was last set to, so a redraw of the same message does not lay it out
    /// again.
    plain_shown: RefCell<String>,
    empty: gtk::Label,
    attachments: gtk::Box,
    /// The attachments the box above holds, so a redraw of the same message keeps its rows.
    attachments_shown: RefCell<Vec<attachments::AttachmentFacts>>,
    web: SecureWebView,
    /// Which reader this is, so the action row, the attachment buttons and the invitation card
    /// name the message *this* view has open rather than whichever the pane last showed.
    source: ReadingSource,
    /// The window the file choosers open over: the mailbox window for the pane, the detached
    /// window for a window, so a save dialog never appears over a different screen.
    window: gtk::Window,
}

impl ReadingPane {
    pub(crate) fn new(
        window: &impl IsA<gtk::Window>,
        sender: relm4::Sender<AppInput>,
        source: ReadingSource,
    ) -> Self {
        let window: gtk::Window = window.as_ref().clone();
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let toolbar = adw::ToolbarView::new();
        let ActionRow {
            header,
            actions,
            export_name,
            print_source,
            print_item,
            rule_item,
            labels_item,
            export_item,
            scheme_toggle,
        } = header::action_row(&window, &source, &sender);
        scheme::follow_the_style_manager(&sender);
        toolbar.add_top_bar(&header);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
        content.set_margin_top(18);
        content.set_margin_bottom(18);
        content.set_margin_start(18);
        content.set_margin_end(18);
        let subject = heading_label();
        let avatar = AvatarSlot::new(48);
        let from = Rc::new(PeopleLine::new(source.clone(), true));
        let recipients = [(); 3].map(|()| Rc::new(PeopleLine::new(source.clone(), false)));
        let date = metadata_label();
        content.append(&subject);
        let identity = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        identity.append(avatar.widget());
        let metadata = gtk::Box::new(gtk::Orientation::Vertical, 2);
        metadata.set_hexpand(true);
        metadata.append(from.widget());
        for line in &recipients {
            metadata.append(line.widget());
        }
        metadata.append(&date);
        let chips = labels::HeaderLabels::new();
        metadata.append(chips.widget());
        identity.append(&metadata);
        content.append(&identity);
        let importance_banner = importance::banner();
        content.append(&importance_banner);

        let remote_banner = adw::Banner::new(l10n::reading_remote_blocked());
        remote_banner.set_button_label(Some(l10n::action_load_images()));
        let input_sender = sender.clone();
        let reader = source.clone();
        remote_banner.connect_button_clicked(move |_| {
            input_sender.emit(AppInput::LoadRemoteImages(reader.clone()));
        });
        content.append(&remote_banner);

        let invitation = InvitationCardView::new();
        content.append(invitation.widget());

        reading_canvas::install_styles();
        let body_stack = gtk::Stack::new();
        body_stack.set_vexpand(true);
        // A spinner is drawn as large as it is allocated, and a stack page fills the body area.
        let spinner = gtk::Spinner::new();
        spinner.set_spinning(true);
        spinner.set_size_request(LOADING_SPINNER_SIZE, LOADING_SPINNER_SIZE);
        spinner.set_halign(gtk::Align::Center);
        spinner.set_valign(gtk::Align::Center);
        body_stack.add_named(&spinner, Some("loading"));
        // An open the core has not yet called slow: no spinner, no words. A stored body arrives
        // in milliseconds, and drawing one on every open flickers instead of reassuring. The page
        // underneath stays, an empty sheet rather than a hole ([`reading_canvas`]).
        body_stack.add_named(&gtk::Box::new(gtk::Orientation::Vertical, 0), Some("blank"));
        let web = SecureWebView::new(DocumentKind::Reading, sender.clone());
        body_stack.add_named(web.widget(), Some("html"));
        let plain = gtk::Label::new(None);
        plain.set_wrap(true);
        plain.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        plain.set_xalign(0.0);
        plain.set_yalign(0.0);
        plain.set_selectable(true);
        crate::ui::linked_text::open_through_gate(&plain);
        let plain_scroll = gtk::ScrolledWindow::new();
        plain_scroll.set_child(Some(&plain));
        body_stack.add_named(&plain_scroll, Some("plain"));
        let empty = gtk::Label::new(None);
        empty.set_wrap(true);
        body_stack.add_named(&empty, Some("empty"));
        // Nothing open: the pane is waiting to be given a message, so it draws no page at all.
        let idle = gtk::Label::new(Some(l10n::reading_empty()));
        idle.set_wrap(true);
        body_stack.add_named(&idle, Some("idle"));
        let error = gtk::Box::new(gtk::Orientation::Vertical, 8);
        error.set_valign(gtk::Align::Center);
        error.append(&gtk::Label::new(Some(l10n::reading_load_error())));
        let retry = gtk::Button::with_label(l10n::action_retry());
        let input_sender = sender;
        let reader = source.clone();
        retry.connect_clicked(move |_| input_sender.emit(AppInput::RetryOpen(reader.clone())));
        error.append(&retry);
        body_stack.add_named(&error, Some("error"));
        content.append(&body_stack);

        let attachments = gtk::Box::new(gtk::Orientation::Vertical, 6);
        content.append(&attachments);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_child(Some(&content));
        toolbar.set_content(Some(&scroll));
        root.append(&toolbar);

        Self {
            root,
            subject,
            avatar,
            from,
            recipients,
            date,
            actions,
            export_name,
            print_source,
            print_item,
            rule_item,
            labels_item,
            chips,
            export_item,
            scheme_toggle,
            scheme: Cell::new(MessageScheme::Light),
            body_shown: document::ShownBody::default(),
            remote_banner,
            importance_banner,
            invitation,
            invitation_generation: Cell::new(None),
            body_stack,
            spinner,
            plain,
            plain_shown: RefCell::default(),
            empty,
            attachments,
            attachments_shown: RefCell::default(),
            web,
            source,
            window,
        }
    }

    pub(crate) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    pub(crate) fn suspend(&self) {
        self.web.clear();
        self.body_shown.forget();
    }

    pub(crate) fn render(
        &self,
        state: &ReadingState,
        app: Option<&Arc<MailcalApp>>,
        webview_available: bool,
        clock: InvitationClock<'_>,
        sender: &relm4::Sender<AppInput>,
    ) {
        for action in &self.actions {
            action.set_sensitive(state.opened.is_some());
        }
        // Decided from the core's mark alone, never from the host the view is in.
        let from_file = state.matches_opened() && state.snapshot.from_file;
        header::show_mailbox_actions(&self.actions, &self.export_item, !from_file);
        let scheme = scheme::current(app);
        scheme::update_toggle(&self.scheme_toggle, scheme);
        let scheme_moved = self.scheme.replace(scheme) != scheme;
        if scheme_moved {
            self.web.set_page(&reading_canvas::canvas_rgba(scheme));
        }
        let Some(opened) = state.opened.as_ref() else {
            self.print_item.set_sensitive(false);
            self.rule_item.set_visible(false);
            self.labels_item.set_visible(false);
            self.chips.clear();
            *self.print_source.borrow_mut() = None;
            self.clear_header(sender);
            self.remote_banner.set_revealed(false);
            importance::show(&self.importance_banner, None);
            self.clear_invitation();
            self.show("idle");
            return;
        };
        let subject = if opened.subject.trim().is_empty() {
            l10n::mail_no_subject()
        } else {
            &opened.subject
        };
        self.subject.set_text(subject);
        // The export is named after the subject on screen, so the untitled case exports under
        // the same words the pane shows.
        *self.export_name.borrow_mut() = export_name_for(subject);
        let date = timestamps::local_date_time(&opened.date, clock.zone, clock.use_24_hour);
        self.date.set_text(&date);
        // Printing lays the page out in a web view, so a host without one has nothing to print
        // with.
        let print = MessagePrint::of(state, subject, &date).filter(|_| webview_available);
        self.print_item.set_sensitive(print.is_some());
        self.rule_item.set_visible(
            !from_file && app.is_some_and(|app| app.rules_offered(opened.account.clone())),
        );
        self.labels_item.set_visible(
            !from_file && app.is_some_and(|app| app.labels_offered(opened.account.clone())),
        );
        *self.print_source.borrow_mut() = print;
        self.avatar.set(&opened.avatar);
        if !state.matches_opened() {
            self.from.set(
                &people::Line {
                    shown: vec![Piece::Text(opened.from.clone())],
                    folded: Vec::new(),
                },
                sender,
            );
            self.set_recipients(&[], sender);
            self.chips.clear();
            self.remote_banner.set_revealed(false);
            importance::show(&self.importance_banner, None);
            // A stale snapshot belongs to the message that was open a moment ago; drawing its card
            // over the one now loading would offer an answer to the wrong meeting.
            self.clear_invitation();
            self.render_attachments(&[], sender);
            self.show("blank");
            return;
        }
        let reading = &state.snapshot;
        self.avatar.set(&AvatarData::from(&reading.avatar));
        importance::show(&self.importance_banner, reading.importance_banner);
        match reading.invitation.as_ref() {
            Some(card) if self.invitation_generation.get() != Some(clock.generation) => {
                self.invitation_generation.set(Some(clock.generation));
                self.invitation.apply(
                    card,
                    clock.zone,
                    clock.use_24_hour,
                    clock.write_status,
                    &self.source,
                    sender,
                );
            }
            // The same card, re-rendered for something else entirely: restate its times if the
            // clock or zone moved, report the write settling, and leave the note alone.
            Some(card) => {
                self.invitation
                    .follow_clock(card, clock.zone, clock.use_24_hour);
                self.invitation.set_write_status(clock.write_status);
            }
            None => self.clear_invitation(),
        }
        self.from.set(
            &people::Line {
                shown: people::sender_pieces(reading, opened),
                folded: Vec::new(),
            },
            sender,
        );
        self.set_recipients(&people::recipient_lines(reading), sender);
        self.chips.show(&opened.account, &reading.labels, sender);
        self.render_attachments(&reading.attachments, sender);
        if reading.pending {
            // The core publishes this only once an open has run long enough to be worth
            // announcing. It carries no body, so it has to be read before the branches that
            // look for one: otherwise a wait draws the "no content" page.
            self.remote_banner.set_revealed(false);
            self.show("loading");
        } else if reading.load_error {
            self.remote_banner.set_revealed(false);
            self.show("error");
        } else if let Some(html) = reading.html.as_deref() {
            if webview_available && app.is_some() {
                self.remote_banner
                    .set_revealed(reading.has_remote_images && !state.load_remote_images);
                self.body_shown
                    .draw(&self.web, html, state.load_remote_images, scheme);
                // Hold the page until the document is actually on it. The view composites on a
                // surface of its own that arrives black, so revealing it the moment a load
                // starts puts a black rectangle in the middle of the pane for as long as the
                // message takes to lay out ([`SecureWebView::painted`]), with the canvas either
                // side of it, which is what makes it read as a flash rather than as loading.
                self.show(if self.web.painted() { "html" } else { "blank" });
            } else {
                self.show_fallback(reading);
            }
        } else if let Some(plain) = reading.plain.as_deref() {
            self.remote_banner.set_revealed(false);
            self.set_plain(plain);
            self.show("plain");
        } else {
            self.remote_banner.set_revealed(false);
            self.empty.set_text(l10n::reading_no_content());
            self.show("empty");
        }
    }

    fn show_fallback(&self, reading: &ReadingSnapshot) {
        self.remote_banner.set_revealed(false);
        if let Some(plain) = reading.plain.as_deref() {
            self.set_plain(plain);
            self.show("plain");
        } else {
            self.empty.set_text(l10n::reading_webview_unavailable());
            self.show("empty");
        }
    }

    /// Sets the plain-text body, unless it already shows exactly this: finding the links and
    /// laying the label out is paid for in proportion to the message.
    fn set_plain(&self, text: &str) {
        if *self.plain_shown.borrow() != text {
            crate::ui::linked_text::set(&self.plain, text);
            text.clone_into(&mut self.plain_shown.borrow_mut());
        }
    }

    fn show(&self, name: &str) {
        self.spinner.set_spinning(name == "loading");
        // Every page but `idle` is a message's body area, so all of them sit on the same sheet
        // and an open changes what is written on the page rather than the page itself.
        reading_canvas::set_drawn(&self.body_stack, name != "idle", self.scheme.get());
        self.body_stack.set_visible_child_name(name);
    }

    fn clear_invitation(&self) {
        self.invitation_generation.set(None);
        self.invitation.clear();
    }

    /// Draws the recipient lines, one per header that names someone, hiding the rest.
    fn set_recipients(&self, lines: &[people::Line], sender: &relm4::Sender<AppInput>) {
        let empty = people::Line::default();
        for (index, line) in self.recipients.iter().enumerate() {
            line.set(lines.get(index).unwrap_or(&empty), sender);
        }
    }

    fn clear_header(&self, sender: &relm4::Sender<AppInput>) {
        self.subject.set_text("");
        self.avatar.clear();
        self.from.set(&people::Line::default(), sender);
        self.set_recipients(&[], sender);
        self.date.set_text("");
        self.attachments_shown.borrow_mut().clear();
        while let Some(child) = self.attachments.first_child() {
            self.attachments.remove(&child);
        }
    }
}

fn heading_label() -> gtk::Label {
    let label = gtk::Label::new(None);
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.add_css_class("title-2");
    label
}

fn metadata_label() -> gtk::Label {
    let label = gtk::Label::new(None);
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.add_css_class("dim-label");
    label
}

#[cfg(test)]
#[path = "tests.rs"]
pub(crate) mod attachment_tests;

#[cfg(test)]
#[path = "from_file_tests.rs"]
pub(crate) mod from_file_tests;
