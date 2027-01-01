//! How the Relm4 component runs the window: the launch, the input queue and the render pass, and
//! how [`AppModel`] comes up once the core has opened.
//!
//! Split from [`super`], which had reached the size limit, along the seam that was already
//! there: that module says what the model *is* and which modules exist, this one says how it
//! comes up and what it does with a message. A child module reaches its parent's private
//! items, so nothing here needed widening to move.

use std::collections::{HashMap, HashSet};

use gtk::prelude::GtkWindowExt;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use super::{
    AppInput, AppModel, AppWindow, PrimaryView, SetupState, calendar::CalendarModel,
    calendar_actions, composer_drafts, connectivity, contacts::ContactsModel,
    host_tasks::HostTasks, launch, launcher_badge, mcp, model, model::ReadingState, notices,
    preferences, runtime_timers, search::SearchState, selection::Selection, send_toast, settings,
    setup_onboarding, sync_line, time_zone, welcome,
};
use crate::{appearance, boot, boot::BootedApp, closing, crash, l10n, logger};

impl SimpleComponent for AppWindow {
    type Init = ();
    type Input = AppInput;
    type Output = ();
    type Root = adw::ApplicationWindow;
    type Widgets = launch::WindowWidgets;

    fn init_root() -> Self::Root {
        let root = adw::ApplicationWindow::new(&relm4::main_adw_application());
        // Here rather than with the shell: the window is presented on the launch page, and a
        // default size set after that is not the size it opens at.
        root.set_title(Some(l10n::app_title()));
        root.set_default_width(1280);
        root.set_default_height(800);
        super::nextcloud_flight::wake_on_return(&root);
        root
    }

    fn init(
        (): Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        // Before the window is presented, so it is never painted in the desktop's scheme first.
        // Read from the store's own file, because the core that owns the setting is not open yet.
        appearance::apply(appearance::at_launch(boot::stored_appearance()));
        appearance::apply_display_hooks();
        let widgets = launch::WindowWidgets::new(root, sender.input_sender().clone());
        launch::open_core(sender.input_sender());
        ComponentParts {
            model: Self::Opening(launch::Opening::default()),
            widgets,
        }
    }

    fn update(&mut self, message: Self::Input, sender: ComponentSender<Self>) {
        match self {
            Self::Open(model) => model.update_message(message, &sender),
            Self::Opening(opening) => match message {
                AppInput::LaunchStatusDue => opening.status_due(),
                AppInput::Booted(Err(failure)) => opening.failed(failure),
                AppInput::RetryLaunch => {
                    if opening.retry() {
                        launch::open_core(sender.input_sender());
                    }
                }
                AppInput::Booted(Ok(booted)) => {
                    let held = opening.take_held();
                    let mut model = Box::new(AppModel::open(booted, sender.input_sender()));
                    if let Some(app) = &model.app {
                        super::composer_scheme::follow_dark_messages(
                            app.display_settings().dark_message_background,
                        );
                    }
                    #[cfg(any(debug_assertions, feature = "dev-harness"))]
                    {
                        model.apply_debug_open_hook();
                        if std::env::var_os("MAILCAL_CALENDAR").is_some() {
                            model.show_calendar();
                        }
                        model.begin_showcase(sender.input_sender());
                    }
                    for input in held {
                        model.update_message(input, &sender);
                    }
                    *self = Self::Open(model);
                }
                other => opening.hold(other),
            },
        }
        // Many paths replace the mailbox snapshot, so the count is read after every message
        // rather than at each of them; an unchanged count sends nothing (`docs/app-badge.md`).
        if let Self::Open(model) = self
            && model.app.is_some()
        {
            model.launcher_badge.show(model.snapshot.unified_unread);
        }
    }

    fn update_view(&self, widgets: &mut Self::Widgets, _sender: ComponentSender<Self>) {
        widgets.render(self);
    }

    /// The app is quitting: what is not stored yet is stored first (`docs/waiting.md`, rule 7).
    fn shutdown(&mut self, _widgets: &mut Self::Widgets, _output: relm4::Sender<()>) {
        if let Self::Open(model) = self
            && let Some(app) = &model.app
        {
            if let Some(feed) = &mut model.list_feed {
                feed.stop();
            }
            closing::store_what_is_unsaved(app);
        }
    }
}

impl AppModel {
    /// The model over the core that opened.
    pub(super) fn open(booted: BootedApp, input: &relm4::Sender<AppInput>) -> Self {
        let snapshot = booted.app.mailbox_list();
        let (app, secrets) = (Some(booted.app), booted.secrets);
        // The core installed the log sink on the way through, so GTK's own warnings and criticals
        // now have somewhere to land (crate::crash).
        crash::capture_toolkit_diagnostics();
        if !mailcal_bindings::give_freed_memory_back() {
            log::warn!(
                "the system did not accept the app's memory settings; the app may use more memory \
                 than usual while mail downloads"
            );
        }
        // The same moment, for the same reason: a fault record needs the file to exist. Linux has
        // no tombstone and no Error Reporting, so the shared log is the only place a segfault in
        // the core or in GTK leaves a trace the user can hand over.
        mailcal_bindings::watch_for_native_faults(
            logger::diagnostic_log_path().to_string_lossy().into_owned(),
        );
        let requires_setup =
            secrets.is_some() && super::account_settings::no_accounts(app.as_deref());
        let flow = welcome::initial_flow(
            secrets.is_some() || welcome::force_in_fixture(),
            requires_setup,
            app.as_deref()
                .is_none_or(|app| app.analytics_consent().asked),
        );
        let welcome_pending = flow.welcome;
        mcp::install(app.as_deref(), input.clone());
        if !welcome_pending && let Some(app) = &app {
            app.report_app_opened();
        }
        let mut setup = SetupState::closed();
        // Whether the card is on offer at all is a property of the build, not of the window, so it
        // is set before either is open. Setting it here rather than beside `open` below is what
        // covers the run where consent comes first: the first-account screen is then opened from
        // the welcome window's answer, several inputs later and nowhere near this file.
        // `signed_in` and the offers are absent by construction: an install with no accounts has
        // not run a pass.
        setup.set_onboarding(setup_onboarding::Onboarding {
            offered: mailcal_bindings::allodia_sign_in_available(),
            ..setup_onboarding::Onboarding::default()
        });
        if flow.setup {
            setup.open(true);
        }
        let calendar = CalendarModel::new(app.as_deref());
        // The core can begin an awaited download before the observer is subscribed. Pull the
        // current progress for the first frame so that opening an unsynced folder never depends on
        // a later progress edge to make its already-active wait visible.
        let (sync_bar, sync_status, requested_refresh) =
            app.as_deref()
                .map_or((None, None, sync_line::idle_refresh()), |app| {
                    let progress = app.sync_progress();
                    (
                        sync_line::sync_bar(&progress),
                        sync_line::sync_status(&progress, &snapshot.accounts),
                        progress.requested_refresh,
                    )
                });
        let network_monitor = connectivity::at_launch(app.as_deref(), input);
        let calendar_input = input.clone();
        let mut calendar_refreshes_remaining = runtime_timers::calendar_refresh_limit();
        let calendar_refresh_timer =
            gtk::glib::timeout_add_local(runtime_timers::calendar_refresh_interval(), move || {
                calendar_input.emit(AppInput::PeriodicCalendarRefresh);
                if let Some(remaining) = &mut calendar_refreshes_remaining {
                    *remaining = remaining.saturating_sub(1);
                    if *remaining == 0 {
                        return gtk::glib::ControlFlow::Break;
                    }
                }
                gtk::glib::ControlFlow::Continue
            });
        super::installed_update::watch(input.clone());
        let timezone_input = input.clone();
        let device_timezone_timer =
            gtk::glib::timeout_add_local(time_zone::poll_interval(), move || {
                timezone_input.emit(AppInput::CheckDeviceTimeZone);
                gtk::glib::ControlFlow::Continue
            });
        let snapshot = super::mailbox_snapshot::HeldSnapshot::new(snapshot);
        let list_feed = app
            .as_deref()
            .and_then(|app| super::list_feed::FeedWait::begin(app, &snapshot, input));
        let mut model = Self {
            app,
            secrets,
            preferences: preferences::global(),
            notices: notices::NoticesState::default(),
            server_change: None,
            _network_monitor: network_monitor,
            _calendar_refresh_timer: calendar_refresh_timer,
            _device_timezone_timer: device_timezone_timer,
            device_zone: time_zone::DeviceZoneMonitor::new(mailcal_bindings::device_time_zone()),
            primary: PrimaryView::Mail,
            snapshot,
            list_feed,
            bar_answer: super::row_menu::BarAnswer::default(),
            expanded_threads: HashSet::new(),
            selection: Selection::default(),
            calendar,
            contacts: ContactsModel::default(),
            search: SearchState::default(),
            reading: ReadingState::new(model::empty_reading()),
            reading_windows: HashMap::new(),
            reading_window_focus: None,
            message_files_opening: HashSet::new(),
            reading_window_seq: 0,
            press_memory: super::press_memory::PressMemory::default(),
            reading_generation: 0,
            signatures_read: 0,
            calendar_settings_read: 0,
            writing_style_read: 0,
            ai_endpoint_read: 0,
            rules_read: 0,
            labels_read: 0,
            automatic_replies_read: 0,
            reply_draft_read: 0,
            pending_mail_delete: None,
            composer: None,
            composer_generation: 0,
            composer_windows: Vec::new(),
            composer_window_seq: 0,
            composer_error: None,
            draft_status: composer_drafts::DraftStatuses::new(),
            pending_navigation: None,
            moving_composer: None,
            pending_mailto: None,
            pending_share: None,
            notification_wait: None,
            draft_check: None,
            draft_check_seq: 0,
            discard_prompt: None,
            notice: None,
            send_toast: send_toast::SendToast::default(),
            sync_status,
            sync_bar,
            requested_refresh,
            webview_available: true,
            calendar_refresh: calendar_actions::CalendarRefreshGate::default(),
            launcher_badge: launcher_badge::LauncherBadge::default(),
            calendar_side: super::calendar::CalendarSide::default(),
            setup,
            settings: settings::SettingsState::default(),
            host_tasks: HostTasks::new(welcome_pending, flow.setup_after_welcome),
            #[cfg(any(debug_assertions, feature = "dev-harness"))]
            showcase_pending: None,
        };
        // Once at launch: what was raised while the core opened was signalled before this model
        // existed.
        model.pull_notices();
        model
    }
}
