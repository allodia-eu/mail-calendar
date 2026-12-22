//! The window while the core opens: the launch view of `docs/boot-sequence.md`.
//!
//! `MailcalApp::new_accounts` opens the engine store, migrations included, so it runs on a worker
//! thread and the window comes up without it. Until its result arrives as [`AppInput::Booted`]
//! there is no [`AppModel`] at all: every other input is held, and handed over in the order it
//! arrived once the model exists.

use std::{path::Path, time::Duration};

use adw::prelude::*;
use mailcal_bindings::{ControlState, HelpPage, help_page_url};

use super::{AppInput, AppModel, controls, icons, shell::AppWidgets};
use crate::{
    boot::{self, LaunchFailure},
    l10n, logger,
    observer::SurfaceObserver,
    secret_items::keyring_file,
};

/// The component behind the main window.
pub(crate) enum AppWindow {
    /// The core is opening on its worker thread, or failed to and waits for Retry.
    Opening(Opening),
    /// The core has opened, and the model owns the window.
    Open(Box<AppModel>),
}

/// What the window holds while the core opens.
#[derive(Debug, Default)]
pub(crate) struct Opening {
    status_due: bool,
    /// Why the last attempt ended without a core.
    failure: Option<LaunchFailure>,
    /// Retry was pressed and its attempt is running.
    retrying: bool,
    /// An attempt Retry started has failed too, so another may not help either.
    retry_failed: bool,
    /// The core's own signals raised while it was being built, and a mail link or share the
    /// launch was handed. The model takes them, in arrival order, the moment it exists.
    held: Vec<AppInput>,
}

impl Opening {
    pub(super) fn view(&self) -> LaunchView {
        match &self.failure {
            Some(failure) => LaunchView::Failed {
                message: match failure {
                    LaunchFailure::AccountsUnreadable => {
                        l10n::status_accounts_unreadable().to_owned()
                    }
                    LaunchFailure::CoreFailed(reason) => l10n::status_connect_failed(reason),
                },
                way_out: (self.retry_failed && *failure == LaunchFailure::AccountsUnreadable)
                    .then(|| way_out(keyring_file().as_deref())),
                retrying: self.retrying,
            },
            None if self.status_due => LaunchView::Status,
            None => LaunchView::Blank,
        }
    }

    /// The attempt ended without a core. Its page stays until an attempt succeeds.
    pub(super) fn failed(&mut self, failure: LaunchFailure) {
        self.failure = Some(failure);
        self.retry_failed |= self.retrying;
        self.retrying = false;
    }

    /// Whether a press of Retry starts an attempt: not while one is running.
    pub(super) fn retry(&mut self) -> bool {
        let starts = self.failure.is_some() && !self.retrying;
        self.retrying |= starts;
        starts
    }

    pub(super) fn status_due(&mut self) {
        self.status_due = true;
    }

    pub(super) fn hold(&mut self, input: AppInput) {
        self.held.push(input);
    }

    pub(super) fn take_held(&mut self) -> Vec<AppInput> {
        std::mem::take(&mut self.held)
    }
}

/// What the launch page shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LaunchView {
    /// Inside the delay: a normal open ends here, and a status raised and removed within it
    /// reads as flicker.
    Blank,
    /// The open has outlasted the delay.
    Status,
    /// The open ended without a mailbox: why, what to do when Retry does not help, and Retry,
    /// running while an attempt is.
    Failed {
        message: String,
        way_out: Option<String>,
        retrying: bool,
    },
}

/// What a person can do about a keyring that stays unreadable (`docs/boot-sequence.md`). It is
/// outside the app: nothing on the page clears anything. `file` is the app's own keyring, where it
/// has one.
fn way_out(file: Option<&Path>) -> String {
    file.map_or_else(
        || l10n::status_accounts_unreadable_step_linux().to_owned(),
        |file| l10n::status_accounts_unreadable_step_linux_file(&file.to_string_lossy()),
    )
}

/// How long the launch page stays blank, as the core exports it.
pub(super) fn status_delay() -> Duration {
    Duration::from_millis(mailcal_bindings::launch_status_after_ms().into())
}

/// Opens the core on a worker thread, and arms the timer that lets the launch page speak.
///
/// The credential store goes into the constructor on the worker, never afterwards
/// (`docs/boot-sequence.md`, invariant 4); [`boot::app`] builds it there.
pub(super) fn open_core(input: &relm4::Sender<AppInput>) {
    let observer = SurfaceObserver::new(input.clone());
    let worker = input.clone();
    std::thread::spawn(move || {
        // A panic here ends the process, as it did when the core opened on the UI thread: a
        // launch page left waiting for a worker that is gone would spin for ever.
        let booted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            boot::app(Box::new(observer))
        }))
        .unwrap_or_else(|_| std::process::abort());
        worker.emit(AppInput::Booted(booted));
    });
    let due = input.clone();
    gtk::glib::timeout_add_local_once(status_delay(), move || {
        due.emit(AppInput::LaunchStatusDue);
    });
}

/// The window's widgets: the launch page until the model exists, then the shell in its place.
pub(crate) struct WindowWidgets {
    root: adw::ApplicationWindow,
    input: relm4::Sender<AppInput>,
    launch: LaunchPage,
    shell: Option<AppWidgets>,
}

impl WindowWidgets {
    pub(super) fn new(root: adw::ApplicationWindow, input: relm4::Sender<AppInput>) -> Self {
        let launch = LaunchPage::new(input.clone());
        root.set_content(Some(launch.widget()));
        Self {
            root,
            input,
            launch,
            shell: None,
        }
    }

    pub(super) fn render(&mut self, window: &AppWindow) {
        match window {
            AppWindow::Opening(opening) => self.launch.render(&opening.view()),
            AppWindow::Open(model) => {
                let shell = self.shell.get_or_insert_with(|| {
                    // Takes the window's content, so the launch page goes with it.
                    let shell = AppWidgets::new(self.root.clone(), self.input.clone());
                    announce_on_screen(&self.root);
                    if let Some(app) = &model.app {
                        super::foreground::follow(app);
                    }
                    shell
                });
                shell.render(model);
            }
        }
    }
}

/// Writes [`logger::WINDOW_ON_SCREEN`] once the mailbox is on screen.
///
/// Not at the launch page: the core installs the log sink as it opens, so a line written before
/// then lands nowhere, and a caller waiting to drive the app needs the shell, not the page in
/// front of it. `map` fires again on a remap, so the line is written once.
fn announce_on_screen(root: &adw::ApplicationWindow) {
    if root.is_mapped() {
        log::info!("{}", logger::WINDOW_ON_SCREEN);
        return;
    }
    let announced = std::cell::Cell::new(false);
    root.connect_map(move |_| {
        if !announced.replace(true) {
            log::info!("{}", logger::WINDOW_ON_SCREEN);
        }
    });
}

/// The launch page: blank, then a centred spinner over [`l10n::status_opening_mailbox`], or why
/// the open failed over a Retry. A header bar with no title keeps the window movable and closable.
struct LaunchPage {
    page: adw::ToolbarView,
    content: adw::Bin,
    input: relm4::Sender<AppInput>,
    drawn: LaunchView,
}

impl LaunchPage {
    fn new(input: relm4::Sender<AppInput>) -> Self {
        let header = adw::HeaderBar::new();
        header.set_show_title(false);
        let content = adw::Bin::new();
        let page = adw::ToolbarView::new();
        page.add_top_bar(&header);
        page.set_content(Some(&content));
        Self {
            page,
            content,
            input,
            drawn: LaunchView::Blank,
        }
    }

    const fn widget(&self) -> &adw::ToolbarView {
        &self.page
    }

    fn render(&mut self, view: &LaunchView) {
        if self.drawn == *view {
            return;
        }
        let child = match view {
            LaunchView::Blank => None,
            LaunchView::Status => Some(opening_status()),
            LaunchView::Failed {
                message,
                way_out,
                retrying,
            } => Some(failure_page(
                message,
                way_out.as_deref(),
                *retrying,
                &self.input,
            )),
        };
        self.content.set_child(child.as_ref());
        if matches!(
            view,
            LaunchView::Failed {
                retrying: false,
                ..
            }
        ) {
            // A failed attempt draws Retry anew, and the keyboard was on the one it replaces.
            // Not on the first thing that takes it, which can be the text or the link to help.
            if let Some(retry) = child.as_ref().and_then(WidgetExt::last_child) {
                retry.grab_focus();
            }
        }
        self.drawn = view.clone();
    }
}

fn centred(spacing: i32) -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, spacing);
    column.set_halign(gtk::Align::Center);
    column.set_valign(gtk::Align::Center);
    column
}

fn opening_status() -> gtk::Box {
    let spinner = gtk::Spinner::new();
    spinner.set_spinning(true);
    spinner.set_size_request(48, 48);
    let status = centred(12);
    status.append(&spinner);
    status.append(&gtk::Label::new(Some(l10n::status_opening_mailbox())));
    status
}

/// Labels of its own rather than an `AdwStatusPage`, whose description is Pango markup: the reason
/// can hold any text.
fn failure_page(
    message: &str,
    way_out: Option<&str>,
    retrying: bool,
    input: &relm4::Sender<AppInput>,
) -> gtk::Box {
    let warning = gtk::Image::from_icon_name(icons::WARNING);
    warning.set_pixel_size(48);
    let input = input.clone();
    let retry = controls::button(
        l10n::action_retry(),
        ControlState {
            enabled: !retrying,
            running: retrying,
        },
        false,
        move || input.emit(AppInput::RetryLaunch),
    );
    retry.add_css_class("pill");
    retry.add_css_class("suggested-action");
    retry.set_halign(gtk::Align::Center);
    let page = centred(18);
    page.set_margin_start(24);
    page.set_margin_end(24);
    page.append(&warning);
    page.append(&paragraph(message));
    if let Some(way_out) = way_out {
        page.append(&paragraph(l10n::status_accounts_unreadable_kept()));
        page.append(&paragraph(way_out));
        let help = gtk::LinkButton::with_label(
            &help_page_url(HelpPage::StoredAccountsUnreadable),
            l10n::status_accounts_unreadable_help(),
        );
        help.set_halign(gtk::Align::Center);
        page.append(&help);
    }
    page.append(&retry);
    page
}

fn paragraph(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_wrap(true);
    // A file's path has no spaces to break at.
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_max_width_chars(48);
    label.set_justify(gtk::Justification::Center);
    // The way out can name a file to copy.
    label.set_selectable(true);
    label
}

#[cfg(test)]
pub(crate) mod tests {
    use adw::prelude::*;

    use super::{
        AppInput, HelpPage, LaunchFailure, LaunchPage, LaunchView, Opening, Path, help_page_url,
        way_out,
    };
    use crate::{
        l10n,
        ui::{controls::tests::spins, mailbox::tests::rendered_labels},
    };

    fn unreadable(retrying: bool, retry_failed: bool) -> LaunchView {
        LaunchView::Failed {
            message: l10n::status_accounts_unreadable().to_owned(),
            way_out: retry_failed.then(|| way_out(None)),
            retrying,
        }
    }

    /// A keyring that cannot be read says so over a Retry that runs while its attempt does, and
    /// the page stays through an attempt that fails too.
    #[test]
    fn a_failed_open_offers_retry_until_an_attempt_succeeds() {
        let mut opening = Opening::default();
        assert!(!opening.retry(), "there is nothing to retry yet");
        opening.failed(LaunchFailure::AccountsUnreadable);
        opening.status_due();
        assert_eq!(opening.view(), unreadable(false, false));

        assert!(opening.retry());
        assert_eq!(opening.view(), unreadable(true, false));
        assert!(!opening.retry(), "one attempt at a time");

        // Another attempt may not help either, so the page says what else there is to do.
        opening.failed(LaunchFailure::AccountsUnreadable);
        assert_eq!(opening.view(), unreadable(false, true));
        assert!(opening.retry());
        assert_eq!(opening.view(), unreadable(true, true));

        opening.failed(LaunchFailure::CoreFailed("disk full".to_owned()));
        assert_eq!(
            opening.view(),
            LaunchView::Failed {
                message: l10n::status_connect_failed("disk full"),
                way_out: None,
                retrying: false,
            }
        );
    }

    /// The page as drawn. Called from the crate's one widget test.
    pub(crate) fn a_failed_launch_says_why_and_retry_spins_while_it_runs() {
        let (sender, receiver) = relm4::channel();
        let mut page = LaunchPage::new(sender);
        let reason = "<b>disk</b> & more";
        page.render(&LaunchView::Failed {
            message: reason.to_owned(),
            way_out: None,
            retrying: false,
        });
        assert_eq!(
            rendered_labels(page.content.upcast_ref()),
            [reason, l10n::action_retry()],
            "the reason is drawn as text, never as markup"
        );
        retry_button(&page).emit_clicked();
        assert!(matches!(receiver.recv_sync(), Some(AppInput::RetryLaunch)));
        assert!(!spins(&page.content));

        page.render(&unreadable(true, false));
        assert!(spins(&page.content) && !retry_button(&page).is_sensitive());
        page.render(&unreadable(false, true));
        assert_eq!(
            rendered_labels(page.content.upcast_ref()),
            [
                l10n::status_accounts_unreadable(),
                l10n::status_accounts_unreadable_kept(),
                l10n::status_accounts_unreadable_step_linux(),
                l10n::status_accounts_unreadable_help(),
                l10n::action_retry(),
            ]
        );
        let help: gtk::LinkButton = retry_button(&page)
            .prev_sibling()
            .and_downcast()
            .expect("the link to help");
        assert_eq!(
            help.uri(),
            help_page_url(HelpPage::StoredAccountsUnreadable)
        );

        page.render(&LaunchView::Blank);
        assert!(page.content.child().is_none());
    }

    /// In a sandbox the keyring is a file of the app's own, and nothing else opens it.
    #[test]
    fn the_way_out_names_the_apps_own_keyring_file_where_there_is_one() {
        let file = "/home/a/.var/app/x/data/keyrings/default.keyring";
        assert!(way_out(Some(Path::new(file))).contains(file));
        assert_eq!(way_out(None), l10n::status_accounts_unreadable_step_linux());
    }

    fn retry_button(page: &LaunchPage) -> gtk::Button {
        page.content
            .child()
            .and_then(|column| column.last_child())
            .and_downcast()
            .expect("the Retry button")
    }

    #[test]
    fn the_page_is_blank_until_the_delay_has_passed() {
        let mut opening = Opening::default();
        assert_eq!(opening.view(), LaunchView::Blank);
        opening.status_due();
        assert_eq!(opening.view(), LaunchView::Status);
    }

    /// A mail link handed to the launch, or a signal the core raised while it was being built,
    /// reaches the model as it would have had the core opened on the UI thread: all of them, in
    /// the order they came.
    #[test]
    fn what_arrives_while_opening_reaches_the_model_in_order() {
        let mut opening = Opening::default();
        opening.hold(AppInput::ShowCalendar);
        opening.hold(AppInput::SyncPressed);
        opening.hold(AppInput::ShowMail);
        assert_eq!(
            format!("{:?}", opening.take_held()),
            "[ShowCalendar, SyncPressed, ShowMail]"
        );
        assert!(
            opening.take_held().is_empty(),
            "nothing is handed over twice"
        );
    }

    #[test]
    fn the_delay_is_the_cores() {
        assert_eq!(
            super::status_delay().as_millis(),
            u128::from(mailcal_bindings::launch_status_after_ms())
        );
    }
}
