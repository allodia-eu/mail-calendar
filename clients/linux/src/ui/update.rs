//! Relm4 input dispatcher, split from the model construction and projection helpers. What each
//! surface signal makes the host read back is [`super::update_pull`].

use adw::prelude::*;
use mailcal_bindings::{Intent, RefreshSurface, Surface};
use relm4::ComponentSender;

use super::{
    AppInput, AppModel, AppWindow, PrimaryView, allodia_subscription::SubscriptionInput,
    calendar::CalendarModel, composer_model::ComposeKind, notification_open::present_main_window,
    reader::ReadingSource, settings::Category, setup_model, switch_trace,
};
use crate::l10n;

impl AppModel {
    /// A refresh a control asked for: reported running until it has ended. Launch, coming back
    /// and opening a pane dispatch their refresh plainly, which reports nothing.
    pub(super) fn request_refresh(&self, surface: RefreshSurface) {
        if let Some(app) = &self.app {
            app.request_refresh(surface);
        }
    }

    pub(super) fn update_message(
        &mut self,
        message: AppInput,
        sender: &ComponentSender<AppWindow>,
    ) {
        match message {
            AppInput::SyncPressed => self.request_refresh(RefreshSurface::Mail),
            AppInput::RefreshCalendar => self.request_refresh(RefreshSurface::Calendar),
            AppInput::PeriodicCalendarRefresh => {
                if self.calendar_refresh.periodic_refresh()
                    && let Some(app) = &self.app
                {
                    app.refresh_calendar_in_background();
                }
            }
            AppInput::SurfaceChanged(surface) => {
                let collect_new_mail = matches!(surface, Surface::MailboxList);
                if collect_new_mail {
                    switch_trace::received();
                }
                self.pull(&surface);
                // A separate server's form follows the core's section, and goes on once it is
                // over; going on may need to send.
                if matches!(
                    surface,
                    Surface::Settings | Surface::AccountPage | Surface::Notices
                ) {
                    self.separate_signalled(sender.input_sender());
                }
                // The browser opens for a sign-in the core now waits on.
                if matches!(surface, Surface::AccountPage) {
                    self.browser_sign_in_signalled(sender.input_sender());
                }
                if collect_new_mail {
                    sender.input_sender().emit(AppInput::CollectNewMail);
                    // After the pull, so the rows this snapshot brought are the ones searched.
                    self.retry_notified_message();
                }
                // The list is a snapshot and the detail is a pull, so refreshing the rows leaves
                // the pane beside them showing what the person held before the save that
                // published this.
                if matches!(surface, Surface::Contacts) {
                    self.contacts_signalled(sender.input_sender());
                }
                #[cfg(any(debug_assertions, feature = "dev-harness"))]
                {
                    self.apply_surface_hooks(&surface, sender.input_sender());
                    crate::agent::surface_changed();
                }
                if collect_new_mail {
                    switch_trace::updated();
                }
            }
            AppInput::NetworkReachabilityChanged(reachable) => {
                self.dispatch(Intent::ReportNetworkReachable { reachable });
            }
            AppInput::CheckDeviceTimeZone => {
                if let Some(zone) = self.device_zone.changed(super::time_zone::device_zone()) {
                    self.dispatch(Intent::ReportDeviceTimeZone { id: zone });
                }
            }
            AppInput::Notice(input) => self.notice_input(input, sender.input_sender()),
            AppInput::ShowMail => self.primary = PrimaryView::Mail,
            AppInput::ShowCalendar => self.show_calendar(),
            AppInput::ShowContacts => self.show_contacts(sender.input_sender().clone()),
            AppInput::RefreshContacts => self.request_refresh(RefreshSurface::Contacts),
            AppInput::SearchContacts(query) => self.search_contacts(query),
            AppInput::ContactsPane(input) => self.contacts_pane(input),
            AppInput::OpenContact(id) => {
                self.open_contact(id, sender.input_sender().clone());
            }
            AppInput::ContactOpened(lookup, detail) => {
                self.contact_opened(lookup, detail.as_deref());
            }
            AppInput::ContactTargetsLoaded(targets) => self.contact_targets_loaded(&targets),
            AppInput::BeginNewContact => self.begin_new_contact(),
            AppInput::EditOpenContact => {
                self.edit_open_contact(sender.input_sender().clone());
            }
            AppInput::BeginEditContact(account, card) => {
                self.begin_edit_contact(account, card, sender.input_sender().clone());
            }
            AppInput::ContactCardLoaded(target, seed) => {
                self.contact_card_loaded(target, seed.map(|seed| *seed));
            }
            AppInput::DeleteOpenContact => self.contacts.begin_delete(),
            AppInput::ConfirmDeleteContact(person, card) => {
                self.contacts.confirm_delete(person, &card);
            }
            AppInput::DeleteContact(target) => self.delete_contact(target),
            AppInput::DismissDeleteContact => self.contacts.close_delete_question(),
            AppInput::SubmitContactForm(intent) => self.submit_contact_form(*intent),
            AppInput::DismissContactEditor => self.dismiss_contact_editor(),
            AppInput::SetCalendarMode(mode) => {
                self.move_calendar(|calendar, app| calendar.set_mode(app, mode));
            }
            AppInput::StepCalendar(direction) => {
                self.move_calendar(|calendar, app| calendar.step(app, direction));
            }
            AppInput::CalendarToday => self.move_calendar(CalendarModel::jump_today),
            AppInput::CalendarPane(input) => self.calendar_pane(input),
            AppInput::ShowCalendarDay(date) => {
                self.move_calendar(|calendar, app| calendar.show_day(app, &date));
            }
            AppInput::PickMonthDay(date) => {
                self.move_calendar(|calendar, app| calendar.pick_month_day(app, &date));
            }
            AppInput::ToggleAllDay => self.calendar.toggle_all_day(),
            AppInput::OpenCalendarEvent(event) => {
                self.with_calendar(|app, calendar| calendar.open_event(app, event));
            }
            AppInput::BeginNewEvent => {
                self.with_calendar(|app, calendar| calendar.begin_create(app));
            }
            AppInput::BeginNewEventAt(slot) => {
                self.with_calendar(|app, calendar| calendar.begin_create_at(app, slot));
            }
            AppInput::BeginEditEvent(scope) => {
                self.with_calendar(|app, calendar| calendar.begin_edit(app, scope));
            }
            AppInput::ExpandEventDraft(draft) => self.calendar.expand_draft(*draft),
            AppInput::ExpandEventDetail => self.calendar.expand_detail(),
            AppInput::SaveEventDraft(draft) => self.save_event(*draft),
            AppInput::DeleteEventDraft(draft) => self.delete_event_draft(*draft),
            AppInput::RequestDeleteEvent(event) => self.request_delete_event(event),
            AppInput::RequestDeleteCurrentEvent => self.calendar.request_delete_current(),
            AppInput::DeleteCalendarEvent(event) => self.delete_calendar_event(event),
            AppInput::RespondToEvent(event, response, reply_subject) => {
                self.respond_to_event(event, response, reply_subject);
            }
            AppInput::DismissCalendarDialog => self.calendar.dismiss_dialog(),
            AppInput::Search(input) => self.search_input(input),
            AppInput::OpenSyncDepthSettings => self.open_sync_depth_settings(),
            AppInput::FetchOlderMessages { account, key } => {
                self.dispatch(Intent::FetchOlderMessages { account, key });
            }
            AppInput::ShowMore => self.dispatch(Intent::ShowMore),
            AppInput::SetListView(change) => self.dispatch(change.intent()),
            AppInput::OpenListedMessage { message, draft } => {
                self.open_or_resume(*message, draft, sender.input_sender());
            }
            AppInput::OpenConversation(thread) => {
                self.open_conversation(&thread, sender.input_sender());
            }
            AppInput::RowMenuPick(pick) => self.perform_row_pick(*pick, sender.input_sender()),
            AppInput::Label(input) => self.label_input(input),
            AppInput::SetThreadExpanded { thread, expanded } => {
                self.set_thread_expanded(&thread, expanded, sender.input_sender());
            }
            AppInput::OpenMessageInWindow(message) => {
                self.put_back_after_double_click();
                self.open_reading_window(*message);
            }
            AppInput::CloseReadingWindow(window) => self.close_reading_window(&window),
            AppInput::CloseComposerWindow(id) => self.close_composer_window(id),
            AppInput::RespondToInvitation(source, answer) => {
                self.respond_to_invitation(&source, *answer);
            }
            AppInput::SelectRow { index, mode } => self.select_row(index, mode),
            AppInput::SelectAllRows => self.selection.select_all(&self.snapshot.rows),
            AppInput::ClearSelection => self.selection.clear(),
            AppInput::BarPick(item) => self.perform_bar_pick(&item, sender.input_sender()),
            AppInput::DeleteSelection => self.delete_selection(sender.input_sender()),
            AppInput::PerformRowsAction { rows, action } => self.perform_rows(rows, action),
            AppInput::PerformMailAction(request) => self.perform_mail_action(*request),
            AppInput::PerformOpenedMailAction { source, action } => {
                self.perform_opened_mail_action(&source, action, sender.input_sender());
            }
            AppInput::DismissPermanentDelete => self.pending_mail_delete = None,
            AppInput::ActivateSidebar(target) => self.activate_sidebar(&target),
            AppInput::ShowOutbox => self.show_outbox(),
            AppInput::Folder(input) => self.folder_input(input),
            AppInput::QueuedSendAction { target, action } => {
                self.queued_send_action(&target, action);
            }
            AppInput::SetAccountExpanded { account, expanded } => {
                self.dispatch(Intent::SetAccountExpanded { account, expanded });
            }
            AppInput::SetFolderExpanded {
                account,
                key,
                expanded,
            } => {
                self.dispatch(Intent::SetFolderExpanded {
                    account,
                    key,
                    expanded,
                });
            }
            AppInput::LoadRemoteImages(source) => self.load_remote_images(&source),
            AppInput::ToggleDarkMessages => {
                if let Some(app) = &self.app {
                    let dark = !app.display_settings().dark_message_background;
                    crate::ui::preference::set(
                        app,
                        mailcal_bindings::PreferenceIntent::SetDarkMessageBackground { dark },
                    );
                }
            }
            AppInput::RetryOpen(source) => self.retry_open(&source),
            AppInput::OpenMailto(prefill) => self.open_mailto(*prefill, sender.input_sender()),
            AppInput::NewMessageTo { source, prefill } => {
                self.open_mailto_from(&source, *prefill, sender.input_sender());
            }
            AppInput::OpenShare(prefill) => self.open_share(*prefill, sender.input_sender()),
            input @ (AppInput::OpenMessageFile(_) | AppInput::MessageFileOpened { .. }) => {
                self.message_file_input(input, sender.input_sender());
            }
            AppInput::OpenAgentDraft(draft) => {
                self.open_agent_draft(*draft, sender.input_sender());
                if let Some(window) = relm4::main_adw_application().active_window() {
                    window.present();
                }
            }
            AppInput::BeginNew => {
                self.begin_compose(
                    &ReadingSource::Pane,
                    ComposeKind::New,
                    sender.input_sender(),
                );
            }
            AppInput::BeginReply { source, all } => self.begin_compose(
                &source,
                if all {
                    ComposeKind::ReplyAll
                } else {
                    ComposeKind::Reply
                },
                sender.input_sender(),
            ),
            AppInput::BeginForward(source) => {
                self.begin_compose(&source, ComposeKind::Forward, sender.input_sender());
            }
            AppInput::ComposerOpened(opened) => self.composer_opened(*opened),
            AppInput::DiscardComposer(host, edited) => self.discard_composer(host, edited),
            AppInput::ComposerUntouched(host) => self.composer_untouched(host),
            AppInput::LeaveComposer(submission) => self.leave_composer(&submission),
            AppInput::PopOutComposer(popped) => {
                self.pop_out_composer(*popped, sender.input_sender());
            }
            AppInput::ComposerPopOutFailed => {
                self.notice = Some(l10n::compose_open_failed().to_owned());
            }
            AppInput::DiscardDraft => self.discard_draft(),
            AppInput::KeepEditing => self.keep_editing(),
            AppInput::SubmitComposer(submission) => self.submit_composer(&submission),
            AppInput::SaveComposerDraft(submission) => self.save_composer_draft(&submission),
            AppInput::SaveAttachment {
                source,
                id,
                destination,
            } => {
                self.save_attachment(&source, id, destination, sender.input_sender().clone());
            }
            AppInput::OpenAttachment {
                source,
                id,
                file_name,
            } => {
                self.open_attachment_or_message(&source, id, &file_name, sender.input_sender());
            }
            AppInput::SaveAllAttachments {
                source,
                directory,
                done,
            } => {
                self.save_all_attachments(&source, directory, done, sender.input_sender().clone());
            }
            AppInput::AttachmentsSaved(saved) => {
                self.notice = Some(
                    if saved {
                        l10n::attachments_saved()
                    } else {
                        l10n::attachments_save_failed()
                    }
                    .to_owned(),
                );
            }
            AppInput::AttachmentSaved(saved) => {
                self.notice = Some(
                    if saved {
                        l10n::attachment_saved()
                    } else {
                        l10n::attachment_save_failed()
                    }
                    .to_owned(),
                );
            }
            AppInput::ExportMessage {
                source,
                destination,
            } => {
                self.export_message(&source, destination, sender.input_sender().clone());
            }
            AppInput::CreateRuleFrom(source) => {
                let opened = self
                    .reader_message(&source)
                    .map(|opened| (opened.account.clone(), opened.key.clone()));
                if let Some((account, key)) = opened {
                    self.create_rule(&account, &key);
                }
            }
            AppInput::MessageExported(saved) => {
                self.notice = Some(
                    if saved {
                        l10n::message_saved()
                    } else {
                        l10n::message_save_failed()
                    }
                    .to_owned(),
                );
            }
            AppInput::PrintFailed => {
                self.notice = Some(l10n::message_print_failed().to_owned());
            }
            AppInput::AttachmentDecoded(result) => {
                self.launch_attachment(result, sender.input_sender().clone());
            }
            AppInput::AttachmentOpenFailed => {
                self.notice = Some(l10n::attachment_open_failed().to_owned());
            }
            // The window answers the launch's inputs before the model exists. A status timer
            // that fires after the core opened still arrives here, with nothing left to show.
            AppInput::WebViewReady
            | AppInput::ReadingBodyPainted
            | AppInput::Booted(_)
            | AppInput::LaunchStatusDue
            | AppInput::RetryLaunch => {}
            AppInput::WebViewUnavailable => {
                self.webview_available = false;
                self.composer_error = self
                    .composer
                    .is_some()
                    .then_some(super::composer_notice::ComposerNotice::Prepare);
            }
            // The Settings button names no category, so it reopens on the last one asked for.
            AppInput::OpenSettings => self.settings.open(None),
            AppInput::OpenSettingsAt(category) => self.settings.open(Some(category)),
            AppInput::OpenAccountSetup => {
                if self.can_open_account_setup() {
                    self.setup.open(false);
                }
            }
            #[cfg(any(debug_assertions, feature = "dev-harness"))]
            AppInput::RestartAccountSetup => {
                self.setup.open(self.has_no_accounts());
                // Removing the last account reopens the first-account screen, and a sign-in may
                // have happened since boot; so the card is re-derived rather than left as it was.
                self.refresh_onboarding_card();
            }
            AppInput::AccountSetupBack => {
                self.abandon_setup_nextcloud_grant();
                self.setup.back_to_address(self.has_no_accounts());
                self.refresh_onboarding_card();
            }
            AppInput::CancelAccountSetup => {
                self.cancel_account_setup(sender.input_sender().clone());
            }
            message @ (AppInput::SetupLinkPicked(..)
            | AppInput::SetupLinksDone(_)
            | AppInput::SetupAddLinkedAccount
            | AppInput::SetupBesideAccount
            | AppInput::SetupUsesChosen(_)
            | AppInput::SetupUsesApplied(..)
            | AppInput::SenderNameNotNeeded) => self.update_setup_flow(message, sender),
            AppInput::ManualAccountSetup(email) => {
                self.setup.show_form(setup_model::manual_form(email, None));
            }
            AppInput::EditDetectedManually => {
                self.edit_detected_manually(sender.input_sender().clone());
            }
            AppInput::SelectAccountKind(form) => {
                self.select_account_kind(*form, sender.input_sender().clone());
            }
            AppInput::ProbeManualJmapSignIn(form) => {
                self.probe_manual_jmap_sign_in(*form, sender.input_sender().clone());
            }
            AppInput::DetectAccount(email) => {
                self.detect_account(email, sender.input_sender().clone());
            }
            AppInput::AccountDetected(email, recommendation) => {
                self.account_detected(email, *recommendation, sender.input_sender().clone());
            }
            AppInput::JmapOAuthAvailable {
                email,
                server_url,
                available,
            } => {
                self.jmap_oauth_available(&email, &server_url, available);
            }
            AppInput::SubmitAccount(submission) => {
                self.submit_account(*submission, sender.input_sender().clone());
            }
            AppInput::AccountAdded(result) => {
                self.account_added(result, sender.input_sender());
            }
            // The four provider sign-ins, each the same shape: start, cancel, the redirect,
            // the outcome. They are a quarter of this match and reached from nowhere else in it,
            // so they live next door (`update_signin.rs`). Listed rather than caught by a
            // wildcard, so a new input variant still has to be handled somewhere by name.
            message @ (AppInput::StartGoogleLogin(..)
            | AppInput::CancelGoogleLogin
            | AppInput::GoogleCallbackReceived(_)
            | AppInput::GoogleFinished(..)
            | AppInput::StartMicrosoftLogin(..)
            | AppInput::CancelMicrosoftLogin
            | AppInput::MicrosoftCallbackReceived(_)
            | AppInput::MicrosoftFinished(..)
            | AppInput::StartJmapLogin(..)
            | AppInput::CancelJmapLogin
            | AppInput::JmapPrepared(..)
            | AppInput::JmapCallbackReceived(_)
            | AppInput::JmapFinished(..)
            | AppInput::ProbeManualImapSignIn(_)
            | AppInput::ImapAuthAnswered { .. }
            | AppInput::StartImapLogin(_)
            | AppInput::CancelImapLogin
            | AppInput::SetupNextcloud(_)
            | AppInput::ImapPrepared(..)
            | AppInput::ImapCallbackReceived(_)
            | AppInput::ImapFinished(..)
            | AppInput::AlreadySetUp(_)) => self.update_sign_in(message, sender),
            AppInput::StartAllodiaSignIn => self.start_allodia(false),
            AppInput::StartAllodiaRegistration => self.start_allodia(true),
            AppInput::ManageAllodiaAccount => self.manage_allodia_account(),
            AppInput::CancelAllodiaSignIn => self.cancel_allodia_sign_in(),
            AppInput::SignOutOfAllodia => self.sign_out_of_allodia(),
            AppInput::AllodiaSubscription(input) => self.allodia_subscription_input(input),
            AppInput::SettingsCategoryShown(category) => {
                self.settings.record_category(category);
                if category != Category::Allodia {
                    self.allodia_subscription_input(SubscriptionInput::Left);
                }
            }
            AppInput::SetUpOfferedAccount(offer) => {
                self.set_up_offered_account(*offer, sender.input_sender().clone());
            }
            AppInput::SenderNameSuggested {
                account,
                suggestion,
            } => self.sender_name_suggested(account, suggestion),
            AppInput::SetAccountSenderName { account, name } => {
                self.set_sender_name(account, name, sender.input_sender().clone());
            }
            AppInput::DismissSenderNamePrompt => {
                self.ask_next_sender_name(sender.input_sender().clone());
            }
            AppInput::Accounts(input) => {
                self.accounts_input(input, sender.input_sender().clone());
            }
            AppInput::AnalyticsDecided(enabled) => {
                if let Some(app) = &self.app {
                    // Opting in counts this session in the core; a second report here would count
                    // it twice.
                    crate::ui::preference::set(
                        app,
                        mailcal_bindings::PreferenceIntent::SetAnalyticsConsent { enabled },
                    );
                }
                self.host_tasks.welcome_pending = false;
                if self.host_tasks.setup_after_welcome {
                    self.setup.open(true);
                    self.host_tasks.setup_after_welcome = false;
                }
            }
            AppInput::CollectNewMail => {
                self.collect_new_mail(sender.input_sender().clone());
            }
            AppInput::BackgroundFinished => {
                self.background_finished(sender.input_sender());
            }
            AppInput::OpenNotifiedMessage(target) => self.open_notified_message(*target),
            AppInput::ShowFromNotification => present_main_window(),
        }
    }
}
