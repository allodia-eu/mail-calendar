//! The attachment row's two rules (it names the file each control acts on, and neither of its
//! lines is ever parsed as markup), the page the body area is drawn on, the overflow menu at the
//! end of the action row, and what the pane's own header leaves to the row above it.

use adw::prelude::PreferencesRowExt;
use gtk::prelude::{ButtonExt, Cast, ObjectExt, WidgetExt};
use mailcal_bindings::{AttachmentRow, CalendarWriteStatus};

use super::{InvitationClock, ReadingPane};
use crate::{
    l10n,
    ui::{
        AppInput, mail_actions,
        reader::ReadingSource,
        reading::attachments::{attachment_button, attachment_row},
    },
};

/// The opened-message header renders the instant in the active display zone.
pub(crate) fn the_reading_header_formats_its_timestamp() {
    let window = adw::ApplicationWindow::builder().build();
    let (sender, _receiver) = relm4::channel::<super::super::AppInput>();
    let pane = ReadingPane::new(&window, sender.clone(), ReadingSource::Pane);
    let raw = "2026-07-20T09:05:00Z";
    let mut snapshot = crate::ui::model::empty_reading();
    snapshot.key = "message".to_owned();
    snapshot.plain = Some("Body".to_owned());
    let mut state = crate::ui::model::ReadingState::new(snapshot);
    state.open(crate::ui::model::OpenedMessage {
        account: "fixture".to_owned(),
        key: "message".to_owned(),
        subject: "Subject".to_owned(),
        from: "Sender".to_owned(),
        date: raw.to_owned(),
        avatar: crate::ui::avatar::AvatarData::from(&crate::ui::model::blank_avatar()),
    });

    pane.render(
        &state,
        None,
        false,
        InvitationClock {
            zone: "Europe/Amsterdam",
            use_24_hour: true,
            write_status: CalendarWriteStatus::Idle,
            generation: 1,
        },
        &sender,
    );

    assert_eq!(pane.date.text(), "2026-07-20 11:05");
    assert_ne!(pane.date.text(), raw);
}

/// The file name is the sender's text. Built through the property builder, `use-markup` lands
/// after the title, so `Q3 & Q4.pdf` is parsed as markup once before the flag turns it off: the
/// row still reads correctly and only the log record tells them apart.
pub(crate) fn an_attachment_name_is_never_parsed_as_markup() {
    let attachment = AttachmentRow {
        id: 1,
        file_name: "Q3 & Q4.pdf".to_owned(),
        media_type: "application/pdf".to_owned(),
        size: 2048,
        opens_as_message: false,
    };
    let window = adw::ApplicationWindow::builder().build();
    let (sender, _receiver) = relm4::channel::<super::super::AppInput>();
    let (row, records) = crate::ui::mailbox::tests::glib_records(|| {
        attachment_row(
            &attachment,
            window.upcast_ref(),
            &ReadingSource::Pane,
            &sender,
        )
    });
    assert!(
        !records.iter().any(|line| line.contains("from markup")),
        "an attachment row must not parse the file name as markup: {records:?}"
    );
    assert!(!row.uses_markup());
    let rendered = labels(row.upcast_ref::<gtk::Widget>());
    assert!(
        rendered.iter().any(|text| text == "Q3 & Q4.pdf"),
        "the file name must render as itself: {rendered:?}"
    );
}

/// The visible label stays the bare verb; a row of file names down the button column would be
/// unreadable, and the file is already the row's title.
pub(crate) fn an_attachment_button_still_reads_as_its_verb() {
    let button = attachment_button(l10n::action_save(), "Q3 report.pdf");
    assert_eq!(button.label().as_deref(), Some(l10n::action_save()));
}

/// Each attachment is a row the keyboard can reach, so its Open and Save buttons are too.
pub(crate) fn the_attachment_rows_sit_in_a_list() {
    let window = adw::ApplicationWindow::builder().build();
    let (sender, _receiver) = relm4::channel::<super::super::AppInput>();
    let pane = ReadingPane::new(&window, sender.clone(), ReadingSource::Pane);
    let mut state = crate::ui::model::ReadingState::new(crate::ui::model::empty_reading());
    state.snapshot.key = "message".to_owned();
    state.snapshot.plain = Some("Body".to_owned());
    state.snapshot.attachments = ["Q3 report.pdf", "Q4 report.pdf"]
        .into_iter()
        .zip(1..)
        .map(|(file_name, id)| AttachmentRow {
            id,
            file_name: file_name.to_owned(),
            media_type: "application/pdf".to_owned(),
            size: 2048,
            opens_as_message: false,
        })
        .collect();
    state.open(opened("message"));
    let clock = InvitationClock {
        zone: "Europe/Amsterdam",
        use_24_hour: true,
        write_status: CalendarWriteStatus::Idle,
        generation: 1,
    };
    pane.render(&state, None, false, clock, &sender);

    let rendered = labels(pane.widget().upcast_ref());
    assert!(
        rendered.iter().any(|text| text == "Q4 report.pdf"),
        "{rendered:?}"
    );
    // Two files: the core offers Save all, in the group's header.
    assert!(
        rendered.iter().any(|text| text == l10n::action_save_all()),
        "{rendered:?}"
    );
    crate::ui::mailbox::tests::every_row_belongs_to_a_list(pane.widget().upcast_ref());
}

/// Every message the shell draws redraws the reading pane too, with whatever it holds, so an open
/// message that nothing changed under must cost the pane nothing: the same attachment rows, and
/// a body label that is not set again. A folder switch redraws the shell several times, and a
/// rebuilt attachment group or a re-laid-out body is paid for on each.
pub(crate) fn a_redraw_of_an_unchanged_message_rebuilds_nothing() {
    let window = adw::ApplicationWindow::builder().build();
    let (sender, _receiver) = relm4::channel::<super::super::AppInput>();
    let pane = ReadingPane::new(&window, sender.clone(), ReadingSource::Pane);
    let mut state = crate::ui::model::ReadingState::new(crate::ui::model::empty_reading());
    state.snapshot.key = "message".to_owned();
    state.snapshot.plain = Some("Body https://example.com/".to_owned());
    let attachment = |id, name: &str| AttachmentRow {
        id,
        file_name: name.to_owned(),
        media_type: "application/pdf".to_owned(),
        size: 2048,
        opens_as_message: false,
    };
    state.snapshot.attachments = vec![attachment(1, "Q3 report.pdf")];
    state.open(opened("message"));
    let draw = |state: &crate::ui::model::ReadingState| {
        pane.render(
            state,
            None,
            false,
            InvitationClock {
                zone: "UTC",
                use_24_hour: true,
                write_status: CalendarWriteStatus::Idle,
                generation: 1,
            },
            &sender,
        );
    };
    draw(&state);
    let group = pane.attachments.first_child();
    assert!(group.is_some(), "the attachment is drawn");
    let body_sets = std::rc::Rc::new(std::cell::Cell::new(0_u32));
    let counted = std::rc::Rc::clone(&body_sets);
    pane.plain
        .connect_notify_local(Some("label"), move |_, _| counted.set(counted.get() + 1));

    draw(&state);

    assert_eq!(
        pane.attachments.first_child(),
        group,
        "same rows, same widgets"
    );
    assert_eq!(body_sets.get(), 0, "the body is not laid out again");

    state.snapshot.attachments = vec![attachment(1, "Q3 report.pdf"), attachment(2, "Q4.pdf")];
    state.snapshot.plain = Some("Another body".to_owned());
    draw(&state);

    assert_ne!(pane.attachments.first_child(), group, "new rows are drawn");
    let rendered = labels(pane.widget().upcast_ref());
    assert!(rendered.iter().any(|text| text == "Q4.pdf"), "{rendered:?}");
    assert_eq!(body_sets.get(), 1, "a changed body is set once");
}

/// The body area is one page for the whole of an open, so a body arriving changes the text on
/// it and never the page itself.
///
/// This drives the sequence the defect showed on: a message drawn, the next one opened while the
/// core's published snapshot is still the *previous* message's (which is every open, because the
/// core publishes once and only when the body is ready), and then that message's body. Leaving
/// the middle step transparent punched a hole in the page for as long as the open took, so the
/// body area went white, black, white on a dark theme.
///
/// The class is the assertion because
/// [`the_drawn_canvas_paints_the_page_the_core_names`](crate::ui::reading::canvas::tests) has
/// already read the pixels it paints; snapshotting the live pane instead would be asserting on
/// whether a frame had been through, which is not what this is about.
pub(crate) fn the_page_survives_the_gap_before_the_next_body_lands() {
    let window = adw::ApplicationWindow::builder().build();
    let (sender, _receiver) = relm4::channel::<super::super::AppInput>();
    let pane = ReadingPane::new(&window, sender.clone(), ReadingSource::Pane);
    let clock = InvitationClock {
        zone: "Europe/Amsterdam",
        use_24_hour: true,
        write_status: CalendarWriteStatus::Idle,
        generation: 1,
    };
    // The page of the scheme the pane resolved, which follows the desktop the suite runs on.
    let drawn = |pane: &ReadingPane| {
        pane.body_stack
            .has_css_class(crate::ui::reading::canvas::class_of(pane.scheme.get()))
    };

    // Nothing open: no message, so no page. The pane is chrome waiting to be given one.
    let mut state = crate::ui::model::ReadingState::new(crate::ui::model::empty_reading());
    pane.render(&state, None, false, clock, &sender);
    assert!(!drawn(&pane));

    // The first message, drawn.
    state.snapshot.key = "first".to_owned();
    state.snapshot.plain = Some("First body".to_owned());
    state.open(opened("first"));
    pane.render(&state, None, false, clock, &sender);
    assert!(drawn(&pane));

    // The second one opened. The core has published nothing for it yet, so the snapshot in hand
    // is still the first message's: the gap the defect lived in.
    state.open(opened("second"));
    assert!(!state.matches_opened());
    pane.render(&state, None, false, clock, &sender);
    assert_eq!(
        pane.body_stack.visible_child_name().as_deref(),
        Some("blank")
    );
    assert!(
        drawn(&pane),
        "the page has to outlast the gap before a body lands, or every open flickers"
    );

    // Its body arrives.
    state.snapshot.key = "second".to_owned();
    state.snapshot.plain = Some("Second body".to_owned());
    pane.render(&state, None, false, clock, &sender);
    assert!(drawn(&pane));

    // A message with no body at all, and a failed open. Both are reached straight from that gap,
    // so a page of their own on either is the same flicker.
    state.snapshot.plain = None;
    pane.render(&state, None, false, clock, &sender);
    assert!(drawn(&pane));
    state.snapshot.load_error = true;
    pane.render(&state, None, false, clock, &sender);
    assert!(drawn(&pane));

    // Closed again: back to chrome, and the idle wording rather than a message's "no content".
    state.close();
    pane.render(&state, None, false, clock, &sender);
    assert!(!drawn(&pane));
    assert_eq!(
        pane.body_stack.visible_child_name().as_deref(),
        Some("idle")
    );
}

fn opened(key: &str) -> crate::ui::model::OpenedMessage {
    crate::ui::model::OpenedMessage {
        account: "fixture".to_owned(),
        key: key.to_owned(),
        subject: "Subject".to_owned(),
        from: "Sender".to_owned(),
        date: "2026-07-20T09:05:00Z".to_owned(),
        avatar: crate::ui::avatar::AvatarData::from(&crate::ui::model::blank_avatar()),
    }
}

fn labels(root: &gtk::Widget) -> Vec<String> {
    let mut found = Vec::new();
    if let Some(label) = root.downcast_ref::<gtk::Label>() {
        found.push(label.text().to_string());
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        found.extend(labels(&node));
        child = node.next_sibling();
    }
    found
}

/// The pane sits a row below the mail surface's actions bar, so it carries neither the window's
/// controls nor its title: a second set of controls lands short of the window's corner, and an
/// `AdwHeaderBar` given no title of its own falls back to the window's, standing the application's
/// name over the message being read.
pub(crate) fn the_reading_header_leaves_the_window_its_corner_and_its_name() {
    let window = adw::ApplicationWindow::builder().build();
    let (sender, _receiver) = relm4::channel::<super::super::AppInput>();
    let pane = ReadingPane::new(&window, sender, ReadingSource::Pane);
    let header = header_bar(pane.widget().clone().upcast_ref::<gtk::Widget>())
        .expect("the pane is headed by its actions");

    assert!(
        !header.shows_end_title_buttons(),
        "the actions bar above the pane holds the window's controls"
    );
    let title = header
        .title_widget()
        .expect("a header with no title widget shows the window's own");
    assert!(
        crate::ui::mailbox::tests::rendered_labels(&title)
            .iter()
            .all(String::is_empty),
        "the header names nothing: the list beside it says which folder this message came from"
    );
}

/// A detached window has no chrome of its own: this bar *is* its titlebar, so it keeps the
/// desktop's controls and shows the window's own name, both of which the pane gives away to the
/// row above it (`../../../docs/reading-window.md`).
pub(crate) fn a_detached_window_keeps_the_controls_and_the_name_the_pane_gives_away() {
    let window = adw::ApplicationWindow::builder().build();
    let (sender, _receiver) = relm4::channel::<super::super::AppInput>();
    let pane = ReadingPane::new(
        &window,
        sender,
        ReadingSource::Window("account/message-a".to_owned()),
    );
    let header = header_bar(pane.widget().clone().upcast_ref::<gtk::Widget>())
        .expect("the window is headed by its actions");

    assert!(
        header.shows_end_title_buttons(),
        "nothing else in a detached window can close it"
    );
    assert!(
        header.title_widget().is_none(),
        "a header with no title widget shows the window's own, which is the message's subject"
    );
}

/// Every button on the row names the reader it was pressed in, so a window replies to, forwards
/// and archives its own message rather than whatever the pane behind it is showing.
pub(crate) fn every_reading_action_names_the_reader_it_was_pressed_in() {
    for source in [
        ReadingSource::Pane,
        ReadingSource::Window("account/message-a".to_owned()),
    ] {
        let window = adw::ApplicationWindow::builder().build();
        let (sender, receiver) = relm4::channel::<super::super::AppInput>();
        let pane = ReadingPane::new(&window, sender, source.clone());
        let pressed = |index: usize| {
            pane.actions[index].emit_clicked();
            receiver.recv_sync().expect("the action reports")
        };

        assert!(matches!(
            pressed(0),
            AppInput::BeginReply { source: named, all: false } if named == source
        ));
        assert!(matches!(
            pressed(1),
            AppInput::BeginReply { source: named, all: true } if named == source
        ));
        assert!(matches!(pressed(2), AppInput::BeginForward(named) if named == source));
        assert!(matches!(
            pressed(3),
            AppInput::PerformOpenedMailAction {
                source: named,
                action: mail_actions::ActionKind::Archive,
            } if named == source
        ));
        assert!(matches!(
            pressed(4),
            AppInput::PerformOpenedMailAction {
                source: named,
                action: mail_actions::ActionKind::MoveToTrash,
            } if named == source
        ));
    }
}

/// The first `AdwHeaderBar` under `root`, in tree order.
fn header_bar(root: &gtk::Widget) -> Option<adw::HeaderBar> {
    if let Some(header) = root.downcast_ref::<adw::HeaderBar>() {
        return Some(header.clone());
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(header) = header_bar(&node) {
            return Some(header);
        }
        child = node.next_sibling();
    }
    None
}

/// The overflow at the end of the action row offers the export, and the name it offers comes
/// from the subject the pane is *drawing*.
///
/// Neither assertion is one an accessibility dump of the running app can make: every message
/// row carries a menu of the same name, so a by-name driver reaches one of those instead of
/// this one, and a file name never enters the tree at all.
pub(crate) fn the_overflow_offers_the_export_named_after_the_subject_on_screen() {
    let window = adw::ApplicationWindow::builder().build();
    let (sender, _receiver) = relm4::channel::<super::super::AppInput>();
    let pane = ReadingPane::new(&window, sender.clone(), ReadingSource::Pane);
    let clock = InvitationClock {
        zone: "Europe/Amsterdam",
        use_24_hour: true,
        write_status: CalendarWriteStatus::Idle,
        generation: 1,
    };
    let overflow = pane
        .actions
        .last()
        .expect("the overflow is the last action");
    // The export is behind the menu, never a sixth button on the row beside archive and trash.
    let menu = mail_actions::tests::popover_content(overflow.upcast_ref::<gtk::Widget>())
        .expect("the overflow carries its menu");
    assert!(
        mail_actions::tests::button(&menu, l10n::action_save_as_eml()).is_some(),
        "the menu offers the export: {:?}",
        labels(&menu)
    );

    // Nothing open: the overflow is as unusable as the buttons beside it.
    let mut state = crate::ui::model::ReadingState::new(crate::ui::model::empty_reading());
    pane.render(&state, None, false, clock, &sender);
    assert!(!overflow.is_sensitive());

    // A message, drawn. A subject holding a separator names one file: flattened, rather than
    // filed under whatever follows the last slash, or written to a directory nobody chose.
    state.snapshot.key = "m1".to_owned();
    state.snapshot.plain = Some("Body".to_owned());
    let mut open = opened("m1");
    open.subject = "Invoices 2026/2027".to_owned();
    state.open(open);
    pane.render(&state, None, false, clock, &sender);
    assert!(overflow.is_sensitive());
    assert_eq!(*pane.export_name.borrow(), "Invoices 2026_2027.eml");

    // An untitled message exports under the placeholder this pane draws, in the app's language,
    // rather than under a second name the core would have to invent in English.
    let mut untitled = opened("m2");
    untitled.subject = "   ".to_owned();
    state.snapshot.key = "m2".to_owned();
    state.open(untitled);
    pane.render(&state, None, false, clock, &sender);
    assert_eq!(
        *pane.export_name.borrow(),
        format!("{}.eml", l10n::mail_no_subject())
    );
}

/// The loading page fills the body area, and a spinner is drawn as large as it is allocated, so
/// one handed the whole page grows to fill a full-screen reading pane.
pub(crate) fn the_reading_spinner_keeps_its_size_in_a_large_body_area() {
    let window = adw::ApplicationWindow::builder().build();
    let (sender, _receiver) = relm4::channel::<super::super::AppInput>();
    let pane = ReadingPane::new(&window, sender.clone(), ReadingSource::Pane);
    let clock = InvitationClock {
        zone: "Europe/Amsterdam",
        use_24_hour: true,
        write_status: CalendarWriteStatus::Idle,
        generation: 1,
    };
    let mut state = crate::ui::model::ReadingState::new(crate::ui::model::empty_reading());
    state.snapshot.key = "slow".to_owned();
    state.snapshot.pending = true;
    state.open(opened("slow"));
    pane.render(&state, None, false, clock, &sender);
    assert_eq!(
        pane.body_stack.visible_child_name().as_deref(),
        Some("loading")
    );

    let stack = &pane.body_stack;
    stack.measure(gtk::Orientation::Horizontal, -1);
    stack.measure(gtk::Orientation::Vertical, 1600);
    stack.size_allocate(&gtk::Allocation::new(0, 0, 1600, 1200), -1);
    let side = super::LOADING_SPINNER_SIZE;
    assert_eq!((pane.spinner.width(), pane.spinner.height()), (side, side));
    // Centred on the page, not pinned to a corner of it: as much room before it as after it.
    let bounds = pane
        .spinner
        .compute_bounds(stack)
        .expect("the spinner sits in the stack");
    assert_eq!(2.0f32.mul_add(bounds.x(), bounds.width()), 1600.0);
    assert_eq!(2.0f32.mul_add(bounds.y(), bounds.height()), 1200.0);
}
