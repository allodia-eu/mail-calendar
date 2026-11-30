//! Three-pane GTK/libadwaita shell and view rendering.

use std::{cell::Cell, rc::Rc, time::Duration};

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;

use super::{
    AppInput, AppModel, PrimaryView,
    calendar::CalendarPane,
    command_bar::CommandBarRow,
    composer::ComposerPane,
    composer_discard::DiscardDraftDialog,
    contacts::ContactsPane,
    destinations::DestinationBar,
    detached::DetachedWindows,
    folder_actions,
    folder_pane::{self, FolderPaneRendering, FolderPaneSelection},
    mail_actions::PermanentDeleteDialog,
    mail_toolbar::{self, MailToolbar},
    mailbox::MailboxRendering,
    mailbox_empty,
    mailbox_progressive::ProgressiveRenderer,
    notice_bar::NoticeBar,
    outbox,
    reader::{ComposerHost, ReadingSource},
    reading::{InvitationClock, ReadingPane},
    search::SearchBar,
    selection_input::{selection_gesture, selection_keys, sync_list},
    selection_pane::SelectionCountPane,
    settings::{PaneComposer, SettingsWindow},
    setup::SetupWindow,
    setup_widgets::SenderNamePrompt,
    shell_sidebar::{Sidebar, restore_pane_width, sidebar_pane},
    sync_line,
    timestamps::MailClock,
    welcome::WelcomeWindow,
};
use crate::l10n;

pub(crate) struct AppWidgets {
    root: adw::ApplicationWindow,
    subtitle: adw::WindowTitle,
    sidebar: gtk::ListBox,
    messages: gtk::ListBox,
    search: SearchBar,
    mail_band: gtk::Box,
    sidebar_column: Sidebar,
    command_bar: CommandBarRow,
    selection_pane: SelectionCountPane,
    primary: gtk::Stack,
    detail: gtk::Stack,
    destinations: DestinationBar,
    calendar: CalendarPane,
    contacts: ContactsPane,
    reading: ReadingPane,
    composer: ComposerPane,
    /// The windows beside the mailbox, and the whole of what closing the mailbox has to sweep
    /// (`docs/reading-window.md`).
    detached: DetachedWindows,
    notices: NoticeBar,
    notice: adw::Banner,
    sync_strip: gtk::Box,
    sync_bar_row: gtk::Box,
    sync_progress: gtk::ProgressBar,
    sync_caption: gtk::Label,
    sync_indeterminate: Rc<Cell<bool>>,
    sync_status: gtk::Label,
    settings: SettingsWindow,
    setup: SetupWindow,
    welcome: WelcomeWindow,
    sender_name: SenderNamePrompt,
    mail_delete: PermanentDeleteDialog,
    discard_draft: DiscardDraftDialog,
    sender: relm4::Sender<AppInput>,
    rendered_snapshot: Option<MailboxRendering>,
    mailbox_renderer: ProgressiveRenderer,
    rendered_pane: Option<FolderPaneRendering>,
    rendered_sidebar_selection: FolderPaneSelection,
    rendered_primary: Option<PrimaryView>,
}

impl AppWidgets {
    pub(super) fn new(root: adw::ApplicationWindow, sender: relm4::Sender<AppInput>) -> Self {
        let notice = adw::Banner::new("");
        // The banner now also carries host error strings (a failed account removal), and
        // `AdwBanner:title` is Pango markup by default: an ampersand would render it blank.
        notice.set_use_markup(false);
        let shell = gtk::Box::new(gtk::Orientation::Vertical, 0);
        shell.append(&notice);
        let notices = NoticeBar::new(&sender);
        shell.append(notices.widget());

        // Every row carries its own handler (folder_pane), so the list needs none: a folder key
        // is unique only within its account, and this pane holds every account's tree.
        let sidebar = gtk::ListBox::new();
        sidebar.set_selection_mode(gtk::SelectionMode::Single);
        sidebar.add_css_class("navigation-sidebar");
        sidebar.update_property(&[AccessibleProperty::Label(l10n::sidebar_accounts())]);
        let sidebar_scroll = gtk::ScrolledWindow::new();
        sidebar_scroll.set_min_content_width(folder_pane::width::MIN);
        sidebar_scroll.set_child(Some(&sidebar));
        let destinations = DestinationBar::new(&sender);
        let calendar = CalendarPane::new(&root, sender.clone());
        let sidebar_column = sidebar_pane(&sidebar_scroll, calendar.side(), &destinations);

        let messages = gtk::ListBox::new();
        // Multiple, so a selection is the platform's own selected state rather than a colour we
        // paint: a screen reader reads it, and Shift+arrow extends it (`docs/list-selection.md`,
        // rule 11). The widget still holds no selection of its own; `sync_selection` draws the
        // model's onto it after every render.
        messages.set_selection_mode(gtk::SelectionMode::Multiple);
        messages.add_css_class("boxed-list");
        messages.update_property(&[AccessibleProperty::Label(l10n::a11y_message_list())]);
        messages.set_widget_name("message-list");
        selection_gesture(&messages, &sender);
        selection_keys(&messages, &sender);
        let command_bar = CommandBarRow::new(&sender);
        let message_scroll = gtk::ScrolledWindow::new();
        message_scroll.set_min_content_width(340);
        message_scroll.set_child(Some(&messages));
        let list_toolbar = adw::ToolbarView::new();
        let list_header = adw::HeaderBar::new();
        list_header.set_show_start_title_buttons(false);
        list_header.set_show_end_title_buttons(false);
        let subtitle = adw::WindowTitle::new(l10n::sidebar_all_inboxes(), "");
        list_header.set_title_widget(Some(&subtitle));
        list_toolbar.add_top_bar(&list_header);
        let search = SearchBar::new(&sender);
        list_toolbar.add_top_bar(search.details());
        list_toolbar.set_content(Some(&message_scroll));
        // One strip under the list: the foreground bar may take a row because the user awaits it;
        // the background hint borrows that same location and never moves the list's top edge.
        let sync_strip = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let sync_bar_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        sync_bar_row.set_margin_top(6);
        sync_bar_row.set_margin_bottom(6);
        sync_bar_row.set_margin_start(12);
        sync_bar_row.set_margin_end(12);
        let sync_progress = gtk::ProgressBar::new();
        sync_progress.set_hexpand(true);
        sync_progress.set_valign(gtk::Align::Center);
        sync_progress.set_pulse_step(0.08);
        let sync_caption = gtk::Label::new(None);
        sync_caption.add_css_class("dim-label");
        sync_caption.add_css_class("caption");
        sync_bar_row.append(&sync_progress);
        sync_bar_row.append(&sync_caption);
        sync_bar_row.set_visible(false);
        sync_strip.append(&sync_bar_row);

        // Plain text because the caption carries an account address; an ampersand in one must
        // render, not fail a markup parse.
        let sync_status = gtk::Label::new(None);
        sync_status.set_xalign(0.0);
        sync_status.set_ellipsize(gtk::pango::EllipsizeMode::End);
        sync_status.set_margin_top(6);
        sync_status.set_margin_bottom(6);
        sync_status.set_margin_start(12);
        sync_status.set_margin_end(12);
        sync_status.add_css_class("dim-label");
        sync_status.add_css_class("caption");
        sync_status.set_visible(false);
        sync_strip.append(&sync_status);
        sync_strip.set_visible(false);
        list_toolbar.add_bottom_bar(&sync_strip);
        let sync_indeterminate = Rc::new(Cell::new(false));
        let pulsing = Rc::clone(&sync_indeterminate);
        let progress = sync_progress.clone();
        gtk::glib::timeout_add_local(Duration::from_millis(120), move || {
            if pulsing.get() && progress.is_visible() {
                progress.pulse();
            }
            gtk::glib::ControlFlow::Continue
        });

        let reading = ReadingPane::new(&root, sender.clone(), ReadingSource::Pane);
        let composer = ComposerPane::new();
        let detail = gtk::Stack::new();
        detail.set_hexpand(true);
        detail.set_vexpand(true);
        // The count several selected rows put over the pane is an overlay on the reading page, not
        // a page of its own: `SelectionCountPane` holds why.
        let selection_pane = SelectionCountPane::new();
        let reading_overlay = gtk::Overlay::new();
        reading_overlay.set_child(Some(reading.widget()));
        reading_overlay.add_overlay(selection_pane.widget());
        detail.add_named(&reading_overlay, Some("reading"));
        detail.add_named(composer.widget(), Some("composer"));
        detail.set_visible_child_name("reading");

        let inner = gtk::Paned::new(gtk::Orientation::Horizontal);
        inner.set_start_child(Some(&list_toolbar));
        inner.set_end_child(Some(&detail));
        inner.set_position(390);
        inner.set_resize_start_child(false);
        inner.set_shrink_start_child(false);
        inner.set_vexpand(true);
        let mail_header = MailToolbar::new(search.entry()).widget().clone();
        let contacts = ContactsPane::new(&root, sender.clone());
        let primary = gtk::Stack::new();
        primary.set_transition_type(gtk::StackTransitionType::Crossfade);
        primary.add_named(&inner, Some("mail"));
        primary.add_named(calendar.widget(), Some("calendar"));
        primary.add_named(contacts.widget(), Some("contacts"));
        let outer = gtk::Paned::new(gtk::Orientation::Horizontal);
        outer.set_start_child(Some(&sidebar_column.pane));
        outer.set_end_child(Some(&primary));
        outer.set_resize_start_child(false);
        outer.set_shrink_start_child(false);
        outer.set_vexpand(true);
        outer.update_property(&[AccessibleProperty::Label(l10n::a11y_resize_folder_pane())]);
        restore_pane_width(&outer, &root);
        command_bar.follow(&outer);
        shell.append(&outer);
        // The header bar and the command bar span the window, over the folder pane too, so the
        // actions stand over the panes they act on and move with the folder pane's divider
        // (`docs/command-bar.md`, rule 2).
        let (frame, mail_band) =
            mail_toolbar::window_frame(&mail_header, command_bar.widget(), &shell);
        root.set_content(Some(&frame));
        // The reading and composer windows were opened out of this one, and leaving them behind
        // would leave the app running as a scatter of message windows with no way back to the
        // list (`docs/reading-window.md`). Each window's own close is what frees the body
        // the core was holding for it.
        let detached = DetachedWindows::default();
        let closing = detached.clone();
        root.connect_close_request(move |_| {
            closing.close_all();
            gtk::glib::Propagation::Proceed
        });

        Self {
            root,
            subtitle,
            sidebar,
            messages,
            search,
            mail_band,
            sidebar_column,
            command_bar,
            selection_pane,
            primary,
            detail,
            destinations,
            calendar,
            contacts,
            reading,
            composer,
            detached,
            notices,
            notice,
            sync_strip,
            sync_bar_row,
            sync_progress,
            sync_caption,
            sync_indeterminate,
            sync_status,
            settings: SettingsWindow::default(),
            setup: SetupWindow::default(),
            welcome: WelcomeWindow::default(),
            sender_name: SenderNamePrompt::default(),
            mail_delete: PermanentDeleteDialog::default(),
            discard_draft: DiscardDraftDialog::default(),
            sender,
            rendered_snapshot: None,
            mailbox_renderer: ProgressiveRenderer::default(),
            rendered_pane: None,
            rendered_sidebar_selection: FolderPaneSelection::default(),
            rendered_primary: None,
        }
    }

    pub(super) fn render(&mut self, model: &AppModel) {
        let calendar_opened = entered_calendar(self.rendered_primary, model.primary);
        self.destinations.sync(model.primary);
        self.sidebar_column.show(model.primary);
        match model.primary {
            PrimaryView::Mail => self.primary.set_visible_child_name("mail"),
            PrimaryView::Calendar => {
                self.calendar.render(
                    &model.calendar,
                    &model.calendar_side,
                    &model.notices.marks,
                    model.app.as_ref(),
                );
                self.primary.set_visible_child_name("calendar");
                if calendar_opened {
                    self.calendar.opened();
                }
            }
            PrimaryView::Contacts => {
                self.contacts.render(&model.contacts);
                self.primary.set_visible_child_name("contacts");
            }
        }
        mail_toolbar::show_mail_chrome(
            &self.mail_band,
            &self.sidebar_column.heading,
            model.primary == PrimaryView::Mail,
        );
        self.rendered_primary = Some(model.primary);
        self.subtitle.set_title(&model.list_title());
        self.subtitle.set_subtitle(&model.subtitle());
        self.search.render(&model.search, &model.snapshot);
        // Two keys, not one: opening an account's tree must not rebuild the message list, which
        // would replace an open conversation's row mid-disclosure.
        let pane = FolderPaneRendering::new(&model.snapshot, &model.notices.marks);
        if self.rendered_pane.as_ref() != Some(&pane) {
            folder_pane::render(
                &self.sidebar,
                &model.snapshot,
                &model.notices.marks,
                &folder_actions::name_check(model.app.clone()),
                &self.sender,
            );
            self.rendered_pane = Some(pane);
        }
        self.rendered_sidebar_selection
            .sync(&self.sidebar, &model.snapshot);
        self.command_bar.align_with(&self.sidebar);
        let mail_clock = MailClock::of(&model.calendar);
        let rendering = MailboxRendering::new(&model.snapshot, &mail_clock);
        if self.rendered_snapshot.as_ref() != Some(&rendering) {
            // One widget, two lists. The Outbox holds no stored mail, so the progressive
            // renderer has nothing to reconcile against and is left out of the path entirely;
            // its own rendered state is cleared so returning to mail rebuilds from scratch
            // rather than reconciling against rows that are no longer on screen.
            if model.snapshot.showing_outbox {
                self.mailbox_renderer = ProgressiveRenderer::default();
                outbox::render(&self.messages, &model.snapshot, &self.sender);
            } else {
                // Before the rows, so the placeholder is in place by the time GTK decides
                // whether the box is empty; the renderer below never has to ask.
                mailbox_empty::render(
                    &self.messages,
                    model.snapshot.empty_reason.as_ref(),
                    &self.sender,
                );
                self.mailbox_renderer.render(
                    &self.messages,
                    &model.snapshot,
                    &model.expanded_threads,
                    &mail_clock,
                    &self.sender,
                );
            }
            self.rendered_snapshot = Some(rendering);
        }
        // After the rows, always: a plain click has already moved the widget's own selection, and
        // this is what brings it back to what the model says (`selection_gesture`).
        sync_list(&self.messages, model, &self.mailbox_renderer);
        let moves = model.move_context();
        self.mailbox_renderer.set_moves(moves.clone());
        self.mailbox_renderer.answer_menus_from(model.app.as_ref());
        let selection = model.selection.summary();
        self.command_bar.render(&model.command_bar(), moves);
        self.selection_pane.render(selection, &model.snapshot.mode);
        let pane = PaneComposer::of(
            model.composer.is_some(),
            self.composer.is_active(model.composer_generation),
        );
        self.settings.give_way(pane, model.draft_check.is_some());
        if let Some(request) = &model.composer {
            if !self.composer.is_active(model.composer_generation) {
                self.reading.suspend();
                let accounts = super::detached::sender_accounts(model);
                self.composer.show(
                    model.composer_generation,
                    request,
                    &accounts,
                    model.app.as_ref(),
                    &self.root,
                    self.sender.clone(),
                );
            }
            if let Some(notice) = model.composer_error {
                self.composer.show_error(notice.text());
            }
            // How this composition's last save ended, re-read whenever the core says some
            // composition's moved (`docs/drafts.md`).
            self.composer.show_draft_hint(model, ComposerHost::Pane);
            self.composer.follow_signatures(model.signatures_read);
            self.composer.follow_reply_draft(model.reply_draft_read);
            // A navigation is waiting for this draft to be left. Issued from here because the
            // model renders behind a shared reference and cannot run the editor round trip itself.
            if let Some(generation) = model.draft_check {
                self.composer.check_draft(generation, &self.sender);
            }
            self.detail.set_visible_child_name("composer");
        } else {
            self.composer.teardown();
            self.reading.render(
                &model.reading,
                model.app.as_ref(),
                model.webview_available,
                InvitationClock {
                    zone: model.calendar.display_zone(),
                    use_24_hour: model.calendar.uses_24_hour(),
                    write_status: model.calendar.write_status(),
                    generation: model.reading_generation,
                },
                &self.sender,
            );
            self.detail.set_visible_child_name("reading");
        }
        self.notice
            .set_title(model.notice.as_deref().unwrap_or_default());
        self.notice.set_revealed(model.notice.is_some());
        self.notices.render(&model.notices.notices, model.primary);
        if let Some(bar) = &model.sync_bar {
            self.sync_caption.set_text(&bar.caption);
            self.sync_indeterminate.set(bar.fraction.is_none());
            sync_line::show_fraction(&self.sync_progress, bar.fraction);
            self.sync_bar_row.set_visible(true);
            self.sync_status.set_visible(false);
        } else {
            self.sync_indeterminate.set(false);
            self.sync_bar_row.set_visible(false);
            sync_line::render_status(&self.sync_status, model.sync_status.as_ref());
        }
        self.sync_strip
            .set_visible(model.sync_bar.is_some() || model.sync_status.is_some());
        self.settings.give_way_to_setup(model.setup.required_open());
        self.settings.render(
            model.settings.render_state(),
            &self.root,
            model.app.as_ref(),
            model.preferences.clone(),
            self.sender.clone(),
        );
        self.settings.follow_signatures(model.signatures_read);
        self.settings.follow_calendar(model.calendar_settings_read);
        self.settings.follow_ai_endpoint(model.ai_endpoint_read);
        self.settings.follow_writing_style(model.writing_style_read);
        self.settings.follow_rules(model.rules_read);
        self.settings
            .follow_automatic_replies(model.automatic_replies_read);
        self.settings.show_notice(
            &model.notices.notices,
            model.settings.render_state().account,
        );
        // Dismiss the required welcome window before presenting required account setup. Both
        // reject user close requests, so this ordering is part of the modal-lifecycle contract.
        self.welcome.render(
            model.host_tasks.welcome_pending,
            &self.root,
            model.app.as_deref(),
            self.sender.clone(),
        );
        let front = self.settings.front_or(&self.root);
        self.setup.render(&model.setup, &front, &self.sender);
        self.sender_name.render(
            model.host_tasks.sender_name_ask.as_ref(),
            &front,
            &self.sender,
        );
        self.mail_delete
            .render(model.pending_mail_delete.as_ref(), &self.root, &self.sender);
        self.discard_draft.render(
            model.discard_prompt == Some(ComposerHost::Pane),
            &self.root,
            &self.sender,
        );
        // Last: a detached window draws the same views as the panes above, and building one takes
        // the toolkit's focus, so the mailbox is brought to the model first.
        self.detached.render(model, &self.sender);
    }
}

fn entered_calendar(previous: Option<PrimaryView>, current: PrimaryView) -> bool {
    current == PrimaryView::Calendar && previous != Some(PrimaryView::Calendar)
}

#[cfg(test)]
mod tests {
    use super::{PrimaryView, entered_calendar};

    #[test]
    fn only_an_entry_to_the_calendar_requests_recentering() {
        assert!(entered_calendar(None, PrimaryView::Calendar));
        assert!(entered_calendar(
            Some(PrimaryView::Mail),
            PrimaryView::Calendar
        ));
        assert!(!entered_calendar(
            Some(PrimaryView::Calendar),
            PrimaryView::Calendar
        ));
        assert!(!entered_calendar(
            Some(PrimaryView::Calendar),
            PrimaryView::Mail
        ));
    }
}
