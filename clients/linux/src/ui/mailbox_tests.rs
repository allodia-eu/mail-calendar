//! Widget-level regressions for the mailbox rows.

use adw::prelude::*;
use mailcal_bindings::{FlatRow, SnapshotRow};

// The oracle every assertion below reads the screen through, and the one the Settings,
// calendar, contacts and reading tests share ([`super::test_tree`]).
pub(crate) use super::test_tree::{
    every_row_belongs_to_a_list, glib_records, labels, rendered_labels,
};
use super::thread_tests::{rendered, reported, row_at};
use crate::ui::{
    composer_header::tests as composer_header, contacts::pane::tests as contacts,
    destinations::tests as destinations, folder_pane::tests as folder_pane,
    invitation::widget_tests as invitation, recipients::field::tests as recipients,
    search::bar::tests as search, settings::signatures::tests as signatures,
};

pub(super) fn fixture(subject: &str) -> FlatRow {
    fixture_from(subject, "sender")
}

fn fixture_from(subject: &str, from: &str) -> FlatRow {
    let mut avatar = crate::ui::model::blank_avatar();
    avatar.initials = "S".to_owned();
    FlatRow {
        labels: Vec::new(),
        more_labels: 0,
        importance: mailcal_bindings::MessageImportance::Normal,
        avatar,
        account: "fixture".to_owned(),
        key: "1".to_owned(),
        subject: subject.to_owned(),
        from: from.to_owned(),
        date: "2026-07-20".to_owned(),
        unread: true,
        flagged: false,
        draft: false,
        has_attachment: true,
        preview: String::new(),
    }
}

/// The crate's one GTK test: see [`super::thread_tests`] for why there is exactly one.
#[test]
fn gtk_rows_composer_and_required_modals_obey_their_contracts() {
    crate::ui::gtk_test_display::init();
    crate::agent::tests::run();
    super::thread_tests::conversation_rows_expand_and_unread_mail_is_bold();
    super::thread_tests::every_mail_row_formats_its_timestamp();
    super::thread_tests::a_conversation_reports_what_the_reader_asked_for();
    super::conversation_tests::run();
    super::cursor_tests::run();
    super::rebind_tests::run();
    crate::ui::icons::tests::every_icon_resolves_to_a_real_glyph();
    crate::ui::settings::dark_messages::tests::the_switch_follows_a_press_made_elsewhere();
    super::update_tests::a_rerender_redraws_only_the_row_that_changed();
    crate::ui::sync_line::widget_tests::a_pulsing_bar_keeps_its_pulse_while_its_count_moves();
    super::update_tests::a_removed_row_leaves_its_neighbours_alone();
    super::update_tests::mail_arriving_at_the_top_does_not_rebuild_the_list_below_it();
    super::update_tests::a_row_that_moved_and_changed_is_drawn_as_it_now_is();
    super::update_tests::a_page_appended_leaves_the_rows_above_it_alone();
    super::update_tests::another_folder_starts_at_the_top_and_the_same_one_keeps_its_place();
    super::update_tests::a_folder_switch_asks_for_no_page_until_the_reader_scrolls();
    super::update_tests::a_folder_switch_reuses_the_row_widgets();
    super::update_tests::a_long_list_builds_widgets_only_for_the_rows_in_view();
    crate::ui::mailbox_empty::widget_tests::
        a_fetching_folders_button_is_busy_and_cannot_be_pressed_again();
    crate::ui::mailbox_empty::widget_tests::the_footer_is_the_last_row_of_the_list();
    crate::ui::mailbox_more::widget_tests::nearing_the_end_asks_once_until_the_rows_change();
    crate::ui::mailbox_more::widget_tests::a_list_asks_again_after_the_user_has_been_elsewhere();
    crate::ui::mailbox_more::widget_tests::a_list_not_yet_drawn_in_full_asks_nothing();
    crate::ui::mail_actions::tests::a_row_menu_draws_the_cores_answer_and_runs_what_is_picked();
    crate::ui::mail_actions::tests::permanent_delete_is_confirmed_before_it_dispatches();
    crate::ui::composer_discard::widget_tests::the_question_discards_only_on_its_discard_button();
    crate::ui::composer_draft::widget_tests::each_navigation_gets_its_own_answer();
    crate::ui::composer_attach::tests::the_drop_target_listens_ahead_of_the_web_view();
    crate::ui::composer_attach::tests::a_paste_shows_the_picture_and_a_drop_asks_about_it();
    crate::ui::composer_file_tiles::tests::
        a_tile_names_its_file_and_its_remove_goes_through_the_core();
    crate::ui::composer_file_tiles::tests::a_tile_draws_its_remove_from_the_cores_state();
    crate::ui::composer_importance::tests::a_pick_goes_through_the_core();
    crate::ui::composer_send_chord::tests::the_chord_goes_through_the_send_button();
    crate::ui::composer_file_tiles::tests::attach_runs_while_files_are_read();
    crate::ui::composer_file_tiles::tests::a_tile_shows_its_picture_or_the_glyph_under_a_summary();
    crate::ui::editor_paste::tests::widget_tests::a_picture_on_the_clipboard_is_read_and_sniffed();
    crate::ui::editor_paste::tests::widget_tests::text_on_the_clipboard_is_left_to_the_page();
    crate::ui::editor_paste::tests::widget_tests::
        formatted_text_on_the_clipboard_is_read_as_written();
    crate::ui::editor_paste::tests::widget_tests::
        a_copied_file_is_seen_even_though_it_carries_no_pixels();
    crate::ui::editor_paste::tests::widget_tests::
        a_script_capable_picture_is_not_a_format_the_host_asks_for();
    crate::ui::editor_paste::tests::widget_tests::the_chord_is_answered_ahead_of_the_web_view();
    crate::ui::editor_paste::tests::widget_tests::
        the_stock_paste_cannot_be_observed_which_is_why_ours_replaces_it();
    crate::ui::editor_paste::tests::widget_tests::only_the_composer_gets_its_own_paste_item();
    crate::ui::calendar::attendees::tests::attendee_rows_never_parse_a_name_as_markup();
    crate::ui::calendar::widget_tests::
        the_create_drag_owns_the_primary_pointer_before_event_buttons();
    crate::ui::calendar::widget_tests::recentring_releases_the_scene_before_value_notification();
    crate::ui::calendar::widget_tests::a_click_on_an_event_does_not_park_focus_on_the_grid();
    crate::ui::calendar::widget_tests::a_grid_shown_for_the_first_time_scrolls_and_frames_itself();
    crate::ui::calendar::widget_tests::a_resized_window_keeps_the_hour_the_reader_was_looking_at();
    crate::ui::calendar::widget_tests::a_scroll_repaints_the_hours_it_reveals();
    crate::ui::calendar::widget_tests::the_day_names_stay_on_screen_when_the_hours_scroll();
    crate::ui::calendar::labels_widget_tests::
        a_title_wraps_by_word_and_a_word_wider_than_the_block_breaks();
    crate::ui::calendar::labels_widget_tests::
        a_label_is_laid_out_once_per_page_however_often_it_is_drawn();
    crate::ui::calendar::widget_tests::
        an_unchanged_page_keeps_its_hit_targets_and_a_new_one_replaces_them();
    crate::ui::calendar::widget_tests::the_loading_pill_follows_the_page_and_stays_on_screen();
    crate::ui::calendar::open_drawn_widget_tests::
        an_event_opened_without_a_click_opens_beside_its_block();
    crate::ui::calendar::labels_widget_tests::a_page_still_loading_draws_its_grid_and_events();
    crate::ui::calendar::dialog_tests::neither_series_question_states_its_title_twice();
    crate::ui::calendar::dialog_tests::the_editor_banner_says_which_events_a_save_reaches();
    crate::ui::calendar::side_pane_widget_tests::
        the_mini_month_marks_today_and_the_shown_days_and_asks_for_a_seat();
    crate::ui::calendar::side_pane_widget_tests::
        the_calendars_list_toggles_through_the_core_and_draws_only_what_changed();
    crate::ui::calendar::side_pane_widget_tests::
        a_calendar_group_heading_carries_its_accounts_notice_mark();
    crate::ui::calendar::side_pane_widget_tests::
        the_folder_column_holds_the_pane_of_the_destination_showing();
    crate::ui::calendar::views_tests::
        an_unchanged_agenda_keeps_its_rows_and_a_changed_one_is_drawn_again();
    crate::ui::calendar::views_tests::
        an_unchanged_month_keeps_its_cells_and_a_changed_one_is_drawn_again();
    crate::ui::calendar::views_tests::a_month_still_loading_keeps_its_cells();
    crate::ui::calendar::views_tests::the_month_rings_the_focus_date();
    crate::ui::calendar::detail_tests::maybe_leaves_the_detail_open_and_it_follows_the_store();
    crate::ui::calendar::detail_tests::decline_asks_before_it_answers_and_then_closes_the_detail();
    crate::ui::calendar::detail_tests::
        the_detail_offers_each_meeting_and_shows_the_notes_without_its_block();
    crate::ui::calendar::invitees_editor::tests::
        the_invitee_list_takes_what_is_typed_and_follows_the_calendar();
    crate::ui::calendar::invitees_editor::tests::
        the_list_the_section_holds_is_the_drafts_and_a_series_shows_who_is_on_it();
    crate::ui::calendar::invitees_editor::tests::one_occurrence_lists_people_and_offers_no_field();
    crate::ui::calendar::scheduling_tests::
        the_assistant_draws_each_person_in_their_group_with_what_is_known_of_them();
    crate::ui::calendar::scheduling_tests::
        the_summary_never_says_everyone_is_free_for_what_was_not_checked();
    crate::ui::calendar::scheduling_tests::a_suggestion_sets_the_start_and_end();
    crate::ui::calendar::scheduling_tests::no_time_found_is_said_only_where_the_core_says_so();
    crate::ui::calendar::scheduling_tests::
        taking_somebody_off_removes_their_row_before_the_core_answers();
    crate::ui::calendar::scheduling_tests::a_room_is_added_as_a_room_and_a_refused_address_says_why(
    );
    crate::ui::calendar::scheduling_tests::an_account_that_cannot_ask_shows_one_line_and_no_rows();
    crate::ui::calendar::scheduling_tests::
        the_assistant_tells_the_core_what_it_opens_with_and_what_changes();
    crate::ui::calendar::scheduling_tests::
        what_is_typed_in_an_add_field_is_taken_in_when_the_form_is_saved();
    crate::ui::calendar::meeting_row::tests::
        the_meeting_row_follows_the_calendar_and_writes_the_pick();
    crate::ui::calendar::meeting_row::tests::
        a_new_events_row_takes_the_default_while_somebody_is_invited_until_a_pick();
    crate::ui::calendar::meeting_row::tests::one_occurrence_draws_no_row();
    crate::ui::calendar::event_actions::tests::
        a_new_event_draws_save_and_discard_then_the_assistant();
    crate::ui::calendar::event_actions::tests::save_waits_on_a_title_and_says_so();
    crate::ui::calendar::event_actions::tests::
        an_edit_adds_delete_and_a_calendar_without_invitations_drops_the_assistant();
    crate::ui::reading::attachment_tests::the_reading_header_formats_its_timestamp();
    crate::ui::reading::attachment_tests::an_attachment_name_is_never_parsed_as_markup();
    crate::ui::reading::attachment_tests::an_attachment_button_still_reads_as_its_verb();
    crate::ui::reading::attachment_tests::the_attachment_rows_sit_in_a_list();
    crate::ui::reading::attachment_tests::a_redraw_of_an_unchanged_message_rebuilds_nothing();
    crate::ui::switch_trace::tests::a_switch_ends_at_the_frame_that_paints_its_render();
    crate::ui::reading::attachment_tests::the_page_survives_the_gap_before_the_next_body_lands();
    crate::ui::reading::attachment_tests::the_reading_spinner_keeps_its_size_in_a_large_body_area();
    crate::ui::reading::attachment_tests::
        the_reading_header_leaves_the_window_its_corner_and_its_name();
    crate::ui::reading::attachment_tests::
        the_overflow_offers_the_export_named_after_the_subject_on_screen();
    crate::ui::reading::attachment_tests::
        a_detached_window_keeps_the_controls_and_the_name_the_pane_gives_away();
    crate::ui::reading::attachment_tests::every_reading_action_names_the_reader_it_was_pressed_in();
    crate::ui::reading::from_file_tests::
        a_message_from_a_file_offers_print_and_its_attachments_only();
    crate::ui::mailbox::window_tests::
        a_second_click_asks_for_a_window_and_a_first_click_asks_for_nothing();
    crate::ui::mailbox::window_tests::
        a_conversations_messages_open_in_windows_and_its_header_does_not();
    crate::ui::mailbox::window_tests::every_message_row_offers_the_window_by_name();
    crate::ui::mailbox::window_tests::
        every_mail_row_leads_with_its_chevron_column_the_dot_and_the_avatar();
    crate::ui::detached::widget_tests::a_reading_window_is_the_mailbox_peer_and_not_a_second_app();
    crate::ui::detached::widget_tests::closing_a_composer_window_asks_no_question();
    crate::ui::detached::widget_tests::a_closed_reading_window_is_freed();
    crate::ui::detached::widget_tests::a_closed_composer_window_is_freed();
    crate::ui::reading::canvas::tests::the_drawn_canvas_paints_the_page_the_core_names();
    crate::ui::reading::canvas::tests::the_web_view_base_is_the_same_page();
    crate::ui::webview::tests::the_readers_zoom_gestures_listen_ahead_of_the_web_view();
    crate::ui::webview::tests::opening_another_message_starts_again_at_its_own_fit();
    crate::ui::webview::tests::a_view_nobody_holds_is_freed();
    crate::ui::composer_layout::tests::the_editor_has_a_height_before_the_column_is_laid_out();
    crate::ui::modal::tests::a_modal_renders_its_title_in_native_chrome_only();
    crate::ui::folder_dialogs::widget_tests::
        a_picker_row_reads_as_a_pane_row_and_only_a_destination_responds();
    crate::ui::folder_dialogs::widget_tests::the_arrow_keys_pass_over_a_row_that_cannot_be_chosen();
    crate::ui::modal::tests::escape_closes_a_modal_as_its_close_button_does();
    crate::ui::modal::tests::a_modal_presented_before_its_parent_waits_for_it();
    crate::ui::avatar::tests::avatars_and_unread_dots_are_presentational();
    crate::ui::avatar::tests::a_scrolled_past_avatar_leaves_nothing_behind();
    crate::ui::avatar_tint::tests::a_glyph_takes_the_swatch_text_colour();
    crate::ui::outbox::tests::the_pane_row_appears_only_while_something_is_waiting();
    crate::ui::outbox::tests::the_pane_highlights_the_outbox_rather_than_everyones_inbox();
    crate::ui::outbox::tests::a_queued_row_states_its_case_and_offers_a_retry_only_when_one_is_safe(
    );
    crate::ui::outbox::tests::
        opening_the_outbox_moves_a_highlight_the_selection_cache_would_have_held();
    crate::ui::outbox::tests::an_emptied_outbox_says_so_rather_than_going_blank();
    crate::ui::settings::tests::the_window_is_on_screen_only_while_it_should_be();
    crate::ui::settings::tests::a_closed_signature_editor_frees_its_view();
    crate::ui::settings::allodia::tests::the_card_names_the_account_by_address_and_offers_a_way_out(
    );
    crate::ui::settings::allodia::tests::a_nameless_account_gets_no_empty_second_line();
    crate::ui::settings::allodia::tests::each_state_offers_exactly_one_action();
    crate::ui::settings::allodia::tests::signed_out_offers_creating_as_well_as_signing_in();
    crate::ui::settings::allodia::tests::a_signed_in_account_can_be_managed_deleted_and_left();
    crate::ui::settings::allodia::tests::a_refused_sign_in_says_it_ended_and_offers_both_ways();
    crate::ui::settings::allodia::tests::neither_the_address_nor_the_failure_is_parsed_as_markup();
    crate::ui::settings::allodia::tests::every_card_row_is_reachable_from_the_keyboard();
    crate::ui::settings::allodia::tests::the_card_draws_what_the_core_says();
    crate::ui::settings::allodia::tests::a_failure_is_said_in_the_cards_words();
    crate::ui::settings::subscription::tests::a_paid_account_names_its_biller_and_says_when();
    crate::ui::settings::subscription::tests::
        a_stores_subscription_is_offered_its_page_and_no_write();
    crate::ui::settings::subscription::tests::no_write_is_drawn_that_the_service_has_not_permitted(
    );
    crate::ui::settings::subscription::tests::
        the_two_writes_that_change_a_charge_ask_before_they_act();
    crate::ui::settings::subscription::tests::a_write_in_flight_stops_a_second_one();
    crate::ui::settings::subscription::tests::the_buy_buttons_name_their_period_and_their_price();
    crate::ui::settings::subscription::tests::an_account_that_cannot_buy_is_offered_nothing();
    crate::ui::settings::subscription::tests::a_store_page_is_offered_on_the_free_half();
    crate::ui::settings::subscription::tests::
        a_grant_that_predates_the_read_offers_the_one_thing_that_fixes_it();
    crate::ui::settings::subscription::tests::every_subscription_row_is_reachable_from_the_keyboard(
    );
    crate::ui::settings::account_sync_mode::tests::
        the_control_offers_three_positions_and_holds_the_one_in_force();
    crate::ui::settings::account_sync_mode::tests::
        the_description_explains_only_the_position_in_force();
    crate::ui::settings::account_sync_mode::tests::choosing_a_position_asks_for_it_once();
    crate::ui::settings::account_sync_mode::tests::
        pressing_the_position_already_in_force_asks_for_nothing();
    crate::ui::settings::account_sync_mode::tests::the_control_is_reachable_from_the_keyboard();
    crate::ui::settings::account_sync_mode::tests::a_running_change_spins_and_a_failed_one_says_so(
    );
    crate::ui::settings::sender_name::tests::
        the_field_shows_the_stored_name_and_return_asks_for_the_typed_one();
    crate::ui::settings::sender_name::tests::re_asserting_the_stored_name_asks_for_nothing();
    crate::ui::settings::videoconferencing::tests::
        the_jitsi_server_field_stores_what_the_core_accepts_and_says_when_it_refuses();
    crate::ui::settings::videoconferencing::tests::
        a_meeting_account_row_names_the_service_and_account_and_opens_its_page();
    crate::ui::settings::videoconferencing::tests::
        an_accounts_default_meeting_opens_on_the_stored_choice_and_stores_a_new_one();
    crate::ui::settings::zoom::tests::each_account_has_its_disconnect_and_connect_asks_the_window();
    crate::ui::settings::zoom::tests::
        a_sign_in_in_the_browser_says_so_with_its_cancel_beneath_connect();
    crate::ui::settings::zoom::tests::a_build_without_zoom_draws_no_connect_and_a_failure_is_said();
    crate::ui::settings::sender_name::tests::clearing_the_field_asks_to_send_as_the_address_alone();
    crate::ui::settings::sender_name::tests::a_provider_held_name_is_shown_without_a_field();
    crate::ui::settings::sender_name::tests::the_field_is_held_while_a_change_runs();
    crate::ui::setup_widgets::sender_name_tests::
        the_step_opens_seeded_and_continue_asks_for_the_field();
    crate::ui::setup_widgets::sender_name_tests::a_provider_with_no_name_opens_the_step_empty();
    crate::ui::setup_widgets::sender_name_tests::skipping_stores_nothing();
    crate::ui::setup_widgets::sender_name_tests::closing_the_window_is_skipping();
    crate::ui::setup_widgets::sender_name_tests::
        the_step_is_rebuilt_only_when_it_asks_about_something_else();
    crate::ui::settings::allodia_sync::tests::
        a_grant_that_predates_the_feature_offers_the_one_thing_that_fixes_it();
    crate::ui::settings::allodia_sync::tests::a_revoked_grant_says_they_are_signed_out();
    crate::ui::settings::allodia_sync::tests::
        a_failure_that_says_nothing_about_the_grant_offers_no_remedy();
    crate::ui::settings::allodia_sync::tests::every_health_row_is_reachable_from_the_keyboard();
    crate::ui::settings::about::assert_about_page_states_version_support_and_attributions();
    crate::ui::settings::general::assert_the_appearance_row_shows_the_stored_choice();
    crate::ui::settings::accounts::tests::an_account_row_opens_its_page();
    crate::ui::controls::tests::
        a_control_spins_while_its_work_runs_and_tells_only_what_the_person_did();
    crate::ui::controls::tests::a_confirmation_closed_without_its_action_answers_no();
    crate::ui::controls::tests::a_switch_keeps_its_place_and_quick_work_draws_nothing_held();
    crate::ui::controls::form::tests::all();
    crate::ui::controls::time::tests::all();
    crate::ui::server_change::tests::the_question_holds_while_allow_runs_and_says_a_failure();
    crate::ui::settings::sign_in_section::tests::the_section_draws_the_switch_its_server_takes();
    crate::ui::settings::sign_in_section::tests::each_route_goes_to_the_sign_in_its_account_takes();
    crate::ui::settings::sign_in_section::tests::
        a_password_is_typed_into_an_empty_field_and_cleared_once_sent();
    crate::ui::settings::sign_in_section::tests::
        a_refused_password_is_typed_again_where_the_section_says_so();
    crate::ui::settings::sign_in_section::tests::a_running_change_holds_every_control();
    crate::ui::settings::sign_in_section::tests::
        a_change_waiting_on_the_browser_can_be_replaced_or_cancelled();
    crate::ui::settings::redraw::tests::a_redraw_keeps_the_persons_place();
    crate::ui::settings::labels::tests::all();
    crate::ui::label_chip::tests::chips_follow_the_labels_they_are_shown();
    crate::ui::unreached::tests::the_question_defaults_to_keeping_and_escape_cancels();
    crate::ui::separate_sign_in_view::tests::the_page_form_opens_over_settings_and_updates_in_place(
    );
    crate::ui::separate_sign_in_view::tests::the_page_form_offers_the_sign_in_in_place();
    crate::ui::send_toast::tests::an_outcome_replaces_sending_and_a_redraw_shows_nothing_twice();
    crate::ui::notice_bar::tests::one_banner_per_screen_and_the_rest_behind_issues();
    crate::ui::notice_bar::tests::a_question_offers_both_answers_and_holds_them_while_one_runs();
    crate::ui::notice_bar::tests::a_notice_that_offers_an_action_and_closes_draws_both();
    // The ampersand has to sit in **both** halves. A property builder applies `use-markup` in
    // GObject's order, not the written one: it landed after `title` but before `subtitle`,
    // so a fixture with an ampersand only in the subject stays silent while every real
    // "Allodia Mail & Calendar" sender warns. Covering both makes the check order-proof.
    let ampersand = crate::ui::mailbox::thread_tests::snapshot(vec![SnapshotRow::Flat {
        row: fixture_from("Research & Development", "Allodia Mail & Calendar"),
    }]);
    let ((list, _sender, _receiver), records) = glib_records(|| rendered(&ampersand, &[]));
    let widget = row_at(&list, 0);
    assert!(
        !records.iter().any(|line| line.contains("from markup")),
        "building a row must not parse the server's text as markup: {records:?}"
    );
    assert!(
        labels(widget.widget().upcast_ref())
            .iter()
            .all(|label| !label.uses_markup())
    );
    // The server's text has to reach the screen intact: an ampersand is not an entity, and a
    // markup-shaped subject is shown, not applied.
    let shown = rendered_labels(widget.widget().upcast_ref::<gtk::Widget>());
    assert!(
        shown.iter().any(|text| text == "Research & Development"),
        "the subject must render as itself, not blank: {shown:?}"
    );
    assert!(
        shown.iter().any(|text| text == "Allodia Mail & Calendar"),
        "the sender subtitle must render in full: {shown:?}"
    );
    assert!(
        shown.iter().any(|text| text == "2026-07-20"),
        "the row's date must render beside it: {shown:?}"
    );

    let hostile = crate::ui::mailbox::thread_tests::snapshot(vec![SnapshotRow::Flat {
        row: fixture("<b>Wire transfer</b>"),
    }]);
    let (hostile, _sender, _receiver) = rendered(&hostile, &[]);
    let hostile_shown = rendered_labels(row_at(&hostile, 0).widget().upcast_ref::<gtk::Widget>());
    assert!(
        hostile_shown
            .iter()
            .any(|text| text == "<b>Wire transfer</b>"),
        "a markup-shaped subject must be shown verbatim, never styled: {hostile_shown:?}"
    );

    let actionable = crate::ui::mailbox::thread_tests::snapshot(vec![SnapshotRow::Flat {
        row: fixture("Quarterly planning"),
    }]);
    let (list, sender, receiver) = rendered(&actionable, &[]);
    row_at(&list, 0).activate();
    assert_eq!(reported(&sender, &receiver), vec!["open 1"]);

    folder_pane::the_pane_draws_every_account_its_folders_and_its_counts();
    folder_pane::a_server_named_row_is_never_parsed_as_markup();
    folder_pane::only_the_account_a_notice_is_about_carries_its_mark();
    folder_pane::the_unified_scope_is_an_expandable_group_with_an_inbox_child();
    crate::ui::folder_pane::reconcile_tests::a_count_change_updates_the_badges_and_keeps_the_rows();
    folder_pane::the_pane_marks_where_the_core_says_we_are();
    folder_pane::moving_the_selection_reuses_the_pane();
    folder_pane::an_optimistic_click_is_not_undone_by_the_previous_snapshot();
    folder_pane::folder_rows_expose_their_navigation_as_a_semantic_action();
    folder_pane::a_nested_folder_is_indented_and_a_shut_one_is_not_drawn();
    folder_pane::a_folder_chevron_toggles_without_navigating();

    crate::ui::command_bar::tests::the_bar_draws_the_cores_items_in_order_and_adds_none();
    crate::ui::command_bar::tests::sync_shows_a_running_refresh_and_is_held_meanwhile();
    crate::ui::command_bar::tests::items_that_do_not_fit_move_from_the_end_into_the_menu();
    crate::ui::command_bar::tests::new_mail_leads_the_bar_as_wide_as_the_folder_pane();
    crate::ui::command_bar::tests::labels_in_the_menu_opens_its_submenu_where_the_core_gives_one();
    crate::ui::command_bar::tests::move_opens_its_submenu_over_the_selection();
    crate::ui::choice_menu::tests::each_choice_is_a_named_radio_item_that_runs_its_action();
    crate::ui::labels_submenu::tests::a_submenu_draws_the_cores_and_a_pick_sends_its_intent();
    crate::ui::move_submenu::tests::a_folder_holding_others_opens_them_and_a_pick_moves_the_rows();
    crate::ui::move_submenu::tests::a_folder_reads_out_its_path();
    crate::ui::selection_pane::tests::
        the_pane_states_the_count_only_while_it_covers_something_worth_covering();

    crate::ui::mail_toolbar::tests::search_and_the_window_controls_belong_to_the_header_bar();
    crate::ui::mail_toolbar::tests::the_header_and_the_command_bar_span_every_pane();

    destinations::the_switcher_navigates_on_a_press_and_stays_quiet_when_the_model_moves();
    destinations::the_switcher_is_pinned_below_the_accounts_and_never_scrolls_with_them();

    contacts::the_list_draws_a_letter_per_section_and_a_badge_only_for_a_merge();
    contacts::a_contacts_own_text_is_never_parsed_as_markup();
    contacts::the_detail_names_the_accounts_only_for_a_merge_and_says_it_is_read_only();
    contacts::the_pane_swaps_between_people_an_empty_state_and_the_placeholder();
    contacts::activating_a_person_opens_them_by_id();
    contacts::the_write_affordances_appear_only_where_a_write_could_land();
    crate::ui::contacts::pane::side_tests::the_pane_lists_the_books_under_their_accounts();
    crate::ui::contacts::pane::side_tests::choosing_a_row_and_opening_a_group_go_through_the_core();
    crate::ui::contacts::pane::side_tests::a_chosen_book_titles_the_list_and_words_its_empty_states(
    );
    crate::ui::contacts::pane::side_tests::a_book_group_heading_carries_its_accounts_notice_mark();

    composer_header::a_new_message_keeps_cc_and_bcc_behind_the_chevron();
    composer_header::a_reply_all_opens_with_its_cc_on_screen();
    composer_header::a_mail_link_opens_with_its_bcc_on_screen();

    recipients::a_seeded_field_draws_every_address_as_a_pill();
    recipients::typing_edits_only_the_trailing_token();
    recipients::removing_a_pill_keeps_what_is_still_being_typed();
    recipients::accepting_a_suggestion_inserts_the_address_bare();
    recipients::the_list_starts_on_the_row_the_core_names();
    recipients::the_key_handler_runs_before_the_entrys_own();
    recipients::the_suggestion_list_holds_no_tab_stop();
    recipients::a_recipients_own_text_is_never_parsed_as_markup();
    recipients::an_ampersand_survives_into_the_pill_and_the_suggestion();
    recipients::the_field_asks_for_the_email_keyboard();
    recipients::undo_takes_back_a_finished_address_without_doubling_it();
    recipients::undo_brings_back_a_removed_recipient();
    recipients::the_undo_chord_is_found_on_a_layout_without_latin_letters();
    recipients::enter_finishes_the_typed_address();
    recipients::an_owners_enter_finishes_nothing();
    recipients::only_focus_outside_the_field_leaves_it();

    search::the_field_sits_between_its_scope_and_its_form();
    search::the_horizon_is_shown_for_a_search_and_nothing_else();
    search::the_scope_menu_draws_the_cores_menu();
    search::a_pick_is_sent_and_a_render_is_not();
    search::the_forms_search_in_follows_the_core();
    search::the_form_is_filled_once_per_opening();
    search::the_forms_search_sends_its_fields();
    search::a_submitted_form_fills_the_field_once();
    search::a_render_behind_the_typing_leaves_the_field_alone();
    search::enter_submits_the_typed_query();
    search::a_recent_search_is_picked_or_forgotten();
    search::escape_leaves_search();
    search::typing_is_debounced_on_the_contracts_beat();

    signatures::a_signatures_own_text_is_never_parsed_as_markup();
    signatures::the_page_is_drawn_from_the_cores_record_and_asks_only_what_the_person_did();
    signatures::an_empty_library_says_so_and_new_signature_opens_the_editor();
    crate::ui::settings::writing_style::tests::all();
    crate::ui::settings::rules::tests::all();
    crate::ui::settings::automatic_replies::tests::all();
    crate::ui::foreground::tests::a_return_to_any_window_tells_the_core_once();
    crate::ui::composer_reply_draft::tests::all();

    invitation::an_invitations_own_text_is_never_parsed_as_markup();
    invitation::an_address_in_the_description_is_a_link();
    invitation::an_account_that_cannot_answer_says_so_instead_of_greying_the_buttons();
    invitation::the_note_and_the_tick_appear_only_where_the_transport_carries_them();
    invitation::a_clock_change_restates_the_times_and_keeps_the_note();
    invitation::a_cancelled_or_superseded_card_states_itself_and_offers_no_answer();
    invitation::an_unread_calendar_withholds_both_the_count_and_the_grid();
    invitation::a_settling_write_is_reported_and_a_settled_one_is_not();

    let application = adw::Application::builder()
        .application_id(format!("{}.composer-test", crate::l10n::APP_ID))
        .build();
    application
        .register(None::<&gtk::gio::Cancellable>)
        .expect("register test application");
    let window = adw::ApplicationWindow::new(&application);
    crate::ui::composer_draft::widget_tests::a_reply_nobody_typed_into_is_not_a_draft(&window);
    crate::ui::composer_draft::widget_tests::a_closed_composer_frees_its_editor(&window);
    crate::ui::composer_draft::widget_tests::only_the_panes_composer_offers_to_pop_out(&window);
    crate::ui::composer_draft::widget_tests::only_a_composer_window_draws_the_window_controls(
        &window,
    );
    crate::ui::composer_draft::widget_tests::the_composer_is_one_column_in_the_contracts_order(
        &window,
    );
    crate::ui::settings::offer_tests::not_offered_settings_holds_none_of_it(&window);

    crate::ui::setup_widget_tests::the_setup_window_offers_each_route_its_own_surface();
    // On screen, as the app's window is: a modal waits for its parent to be (`modal::present`).
    crate::ui::modal::tests::on_screen(&window);
    crate::ui::setup_onboarding_tests::the_first_account_screen_offers_an_allodia_account(&window);
    crate::outside_request::tests::
        a_request_from_another_app_brings_the_window_forward_without_activating_the_app();
    crate::ui::gtk_test_display::assert_no_criticals();
}
