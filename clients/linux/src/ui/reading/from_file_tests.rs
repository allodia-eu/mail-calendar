//! What the reading view offers for a message from a file (`docs/reading-actions.md`, "A message
//! from a file"): the overflow with Print, and the attachment bar, and nothing that needs a
//! mailbox. Functions rather than `#[test]`s, called from [`crate::ui::mailbox::tests`], because
//! the crate initialises GTK exactly once.

use gtk::prelude::{ButtonExt, WidgetExt};
use mailcal_bindings::{AttachmentRow, CalendarWriteStatus};

use super::{InvitationClock, ReadingPane};
use crate::{
    l10n,
    ui::{
        AppInput,
        avatar::AvatarData,
        model::{OpenedMessage, ReadingState, blank_avatar, empty_reading},
        reader::ReadingSource,
    },
};

const WINDOW: &str = "file:/home/someone/saved.eml";

fn state(key: &str, from_file: bool) -> ReadingState {
    let mut state = ReadingState::new(empty_reading());
    state.snapshot.key = key.to_owned();
    state.snapshot.plain = Some("Body".to_owned());
    state.snapshot.from_file = from_file;
    state.snapshot.attachments = ["report.csv", "notes.txt"]
        .into_iter()
        .zip(1..)
        .map(|(file_name, id)| AttachmentRow {
            id,
            file_name: file_name.to_owned(),
            media_type: "text/plain".to_owned(),
            size: 64,
            opens_as_message: false,
        })
        .collect();
    state.open(OpenedMessage {
        account: if from_file {
            String::new()
        } else {
            "fixture".to_owned()
        },
        key: key.to_owned(),
        subject: "Saved".to_owned(),
        from: "Reports".to_owned(),
        date: "2026-01-09T14:15:00Z".to_owned(),
        avatar: AvatarData::from(&blank_avatar()),
    });
    state
}

fn clock() -> InvitationClock<'static> {
    InvitationClock {
        zone: "UTC",
        use_24_hour: true,
        write_status: CalendarWriteStatus::Idle,
        generation: 1,
    }
}

/// The names of the reading actions on screen, in the row's order, and whether Save as .eml and
/// Create rule are in the overflow. Each widget's own flag: the overflow's items sit in a popover
/// that is not open, so none of them is drawn.
fn offered(pane: &ReadingPane) -> (Vec<String>, bool, bool) {
    let actions = pane
        .actions
        .iter()
        .filter(|action| action.get_visible())
        .map(|action| action.tooltip_text().map_or_else(String::new, String::from))
        .collect();
    (
        actions,
        pane.export_item.get_visible(),
        pane.rule_item.get_visible(),
    )
}

/// A file has no account and no folder: no reply, reply all, forward, archive or delete, no Save
/// as .eml and no Create rule. The overflow stays, with Print, and so do the attachments with
/// Save all. A mailbox message drawn next in the same view gets every action back.
pub(crate) fn a_message_from_a_file_offers_print_and_its_attachments_only() {
    let window = adw::Window::new();
    let (sender, _receiver) = relm4::channel::<AppInput>();
    let pane = ReadingPane::new(
        &window,
        sender.clone(),
        ReadingSource::Window(WINDOW.into()),
    );

    pane.render(&state(WINDOW, true), None, false, clock(), &sender);
    let (actions, export, rule) = offered(&pane);
    assert_eq!(actions, [l10n::a11y_more_actions()], "the overflow alone");
    assert!(!export, "a file is already its own .eml");
    assert!(!rule, "a file has no account to make a rule in");
    assert!(pane.print_item.get_visible(), "Print stays in the overflow");
    assert_eq!(
        pane.print_item.label().as_deref(),
        Some(l10n::action_print())
    );
    let attachments = pane.attachments_shown.borrow().len();
    assert_eq!(attachments, 2, "the attachment bar stays");

    pane.render(&state("message", false), None, false, clock(), &sender);
    let (actions, export, _) = offered(&pane);
    assert_eq!(actions.len(), 6, "a mailbox message offers every action");
    assert!(export);
}
