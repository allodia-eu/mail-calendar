//! Neither series question repeats its own title inside its body.
//!
//! `modal::new` renders the title in the client-side title bar, once: so a `title-2` label
//! saying the same thing again is the title twice on one small window. Every other client asks
//! the question once, in the dialog's title, and the rule is already pinned for the shared
//! chrome by `modal::tests::a_modal_renders_its_title_in_native_chrome_only`; these two windows
//! are where it can be broken again, because each builds its own body.

use adw::prelude::*;
use mailcal_bindings::{EventDraftScope, SeriesEditWarning};

use super::{
    super::AppInput,
    dialogs::present,
    dialogs_series::{present_delete_scope, present_series_warning},
    editor::tests::edit_draft,
    model::{CalendarDialog, DeleteRequest, EventIdentity},
};
use crate::{l10n, ui::mailbox::tests::rendered_labels};

fn delete_request() -> DeleteRequest {
    DeleteRequest {
        identity: EventIdentity {
            account: "alice@test.local".to_owned(),
            key: "onboarding".to_owned(),
            occurrence: "2026-08-27T13:00:00".to_owned(),
        },
        is_recurring: true,
    }
}

/// The visible window whose title bar carries `title`, and every label in its body.
fn body_labels(title: &str) -> Vec<String> {
    let window = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
        .find(|window| window.title().as_deref() == Some(title))
        .expect("the dialog put a window on screen");
    let body = window.child().expect("the dialog has a body");
    let labels = rendered_labels(&body);
    window.close();
    labels
}

pub(crate) fn neither_series_question_states_its_title_twice() {
    let parent = adw::ApplicationWindow::builder().build();
    let (sender, _receiver) = relm4::channel::<AppInput>();

    present_delete_scope(&parent, &delete_request(), sender.clone());
    let scope = l10n::event_series_scope_delete_title();
    let labels = body_labels(scope);
    assert!(
        !labels.iter().any(|label| label == scope),
        "the scope question states its title in the body as well as the title bar: {labels:?}"
    );
    // The answers are what the body is for, so this is not an empty-window assertion.
    assert!(
        labels
            .iter()
            .any(|label| label == l10n::event_series_scope_this())
    );
    assert!(
        labels
            .iter()
            .any(|label| label == l10n::event_series_scope_all())
    );

    present_series_warning(&parent, &SeriesEditWarning::RenamesSpread, || {});
    let warning = l10n::event_series_warning_title();
    let labels = body_labels(warning);
    assert!(
        !labels.iter().any(|label| label == warning),
        "the series warning states its title in the body as well as the title bar: {labels:?}"
    );
    // What it costs still has to be said, or the question is unanswerable.
    assert!(
        labels
            .iter()
            .any(|label| label == l10n::event_series_warning_renames())
    );
}

/// The editor says how far a save reaches.
///
/// The scope is answered before the editor opens, and the banner says what the answer was: every
/// event of the series, or this one occurrence.
pub(crate) fn the_editor_banner_says_which_events_a_save_reaches() {
    let parent = adw::ApplicationWindow::builder().build();
    let (sender, _receiver) = relm4::channel::<AppInput>();
    let note = l10n::event_series_note();
    let fallback = parent.clone().upcast::<gtk::Widget>();

    present(
        &parent,
        &fallback,
        &CalendarDialog::Editor(edit_draft(EventDraftScope::Series)),
        sender.clone(),
        None,
        true,
    );
    let labels = body_labels(l10n::event_edit_title());
    assert!(
        labels.iter().any(|label| label == note),
        "an editor on the series says how far a save reaches: {labels:?}"
    );

    present(
        &parent,
        &fallback,
        &CalendarDialog::Editor(edit_draft(EventDraftScope::Occurrence)),
        sender,
        None,
        true,
    );
    let labels = body_labels(l10n::event_edit_title());
    assert!(
        labels
            .iter()
            .any(|label| label == l10n::event_scope_banner_occurrence()),
        "an editor on one occurrence says so: {labels:?}"
    );
    assert!(
        !labels.iter().any(|label| label == note),
        "one occurrence is not described as the whole series: {labels:?}"
    );
}
