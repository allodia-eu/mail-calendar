//! Widget assertions for leaving a composer: that one navigation leaves it once, that a reply
//! nobody typed into is not a draft, and that only the pane's composer can be popped out. The pure
//! dirtiness rule is unit-tested beside it in [`super`], and the Discard question's own two buttons
//! in [`super::super::composer_discard`].

use adw::prelude::*;
use webkit6::prelude::WebViewExt;

use super::super::{
    AppInput,
    composer::ComposerPane,
    composer_model::{Caret, ComposeContext, ComposeKind, new_composition},
    icons,
    reader::ComposerHost,
    setup_widget_tests::descendants,
};
use crate::l10n;

/// The pane answers a request once and ignores the re-renders that follow it, which is why each
/// navigation away from a draft has to arrive with its own number. Give two of them the same one,
/// the composer's generation, say, which does not move while one draft is open; and the second
/// click, made while the first was still being answered, gets no answer and goes nowhere. That
/// half lives in `AppModel::open_message`; this covers the pane it depends on.
pub(crate) fn each_navigation_gets_its_own_answer() {
    let pane = crate::ui::composer::ComposerPane::new();
    let (sender, receiver) = relm4::channel::<AppInput>();

    pane.check_draft(1, &sender);
    assert!(
        matches!(
            receiver.recv_sync(),
            Some(AppInput::ComposerUntouched(ComposerHost::Pane))
        ),
        "a pane with no draft has nothing to keep"
    );

    // The same request again is the re-render, not a new click. Nothing may follow it, which a
    // marker sent afterwards proves: it has to be the very next thing out of the channel.
    pane.check_draft(1, &sender);
    sender.emit(AppInput::KeepEditing);
    assert!(
        matches!(receiver.recv_sync(), Some(AppInput::KeepEditing)),
        "one navigation must not leave the draft twice"
    );

    pane.check_draft(2, &sender);
    assert!(
        matches!(
            receiver.recv_sync(),
            Some(AppInput::ComposerUntouched(ComposerHost::Pane))
        ),
        "the next navigation must get its own answer"
    );
}

/// A shown reply whose To is seeded and which nobody has typed into is not a draft: leaving it
/// saves nothing, and Discard does not ask about a message nobody wrote.
pub(crate) fn a_reply_nobody_typed_into_is_not_a_draft(window: &adw::ApplicationWindow) {
    let (sender, _receiver) = relm4::channel::<AppInput>();
    let pane = ComposerPane::new();
    let request = reply(ComposerHost::Pane);
    pane.show(
        42,
        &request,
        &[("fixture".to_owned(), "sender@example.test".to_owned())],
        None,
        window,
        sender,
    );

    assert!(pane.is_active(42));
    assert!(pane.widget().first_child().is_some());
    let guard = pane
        .draft_cell()
        .borrow()
        .clone()
        .expect("the shown composer has its guard");
    assert!(
        !guard.header_edited(),
        "a reply nobody typed into is not a draft"
    );
    pane.teardown();
    assert!(pane.widget().first_child().is_none());
}

/// A composer that is torn down frees its editor, and with it the editor's web process: each one
/// kept is a process of its own, and the next composers stop drawing once enough have piled up.
/// A handler that holds the editor, or a widget whose handler does, keeps it alive.
pub(crate) fn a_closed_composer_frees_its_editor(window: &adw::ApplicationWindow) {
    let (sender, _receiver) = relm4::channel::<AppInput>();
    let pane = ComposerPane::new();
    pane.show(
        45,
        &reply(ComposerHost::Pane),
        &[("fixture".to_owned(), "sender@example.test".to_owned())],
        None,
        window,
        sender,
    );
    let editor = descendants::<webkit6::WebView>(pane.widget().upcast_ref())
        .into_iter()
        .next()
        .expect("the composer's editor")
        .downgrade();
    pane.teardown();
    // A reply the page has not answered yet holds the editor until it arrives.
    let context = gtk::glib::MainContext::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while editor.upgrade().is_some() && std::time::Instant::now() < deadline {
        context.iteration(false);
    }
    assert!(
        editor.upgrade().is_none(),
        "the closed composer's editor is still alive"
    );
}

/// The composer is one column: the header, the action row, the notes, the files, then the editor,
/// and nothing in it but the message's box with a vertical scroll of its own
/// (`docs/composer-layout.md`, rules 1 and 2). A popup is drawn over the column, so one inside a
/// popover is not in it.
pub(crate) fn the_composer_is_one_column_in_the_contracts_order(window: &adw::ApplicationWindow) {
    let (sender, _receiver) = relm4::channel::<AppInput>();
    let pane = ComposerPane::new();
    pane.show(
        44,
        &reply(ComposerHost::Pane),
        &[("fixture".to_owned(), "sender@example.test".to_owned())],
        None,
        window,
        sender,
    );
    let scrolls: Vec<gtk::ScrolledWindow> =
        descendants::<gtk::ScrolledWindow>(pane.widget().upcast_ref())
            .into_iter()
            .filter(|scroll| scroll.ancestor(gtk::Popover::static_type()).is_none())
            .collect();
    assert_eq!(scrolls.len(), 1, "one scroll, around the whole composer");
    let column = &scrolls[0];
    // It scrolls, but draws no bar: the message's box draws the one there is (rule 2).
    assert_eq!(column.vscrollbar_policy(), gtk::PolicyType::External);
    assert_eq!(column.hscrollbar_policy(), gtk::PolicyType::Never);
    // GTK's own scroll to the focus would show the whole editor on a click in the message, which
    // is the column at its end with the header carried away; the column follows the focus itself.
    let viewport = column
        .child()
        .and_downcast::<gtk::Viewport>()
        .expect("the column's own viewport");
    assert!(!viewport.is_scroll_to_focus());
    let content = descendants::<gtk::Box>(column.upcast_ref())
        .into_iter()
        .next()
        .expect("the column holds the composer");
    let order: Vec<gtk::Widget> =
        std::iter::successors(content.first_child(), gtk::Widget::next_sibling).collect();
    assert_eq!(order.len(), 7, "{order:?}");
    assert!(order[0].is::<gtk::Grid>(), "the header first");
    assert!(
        descendants::<gtk::Label>(&order[1])
            .iter()
            .any(|label| label.text() == l10n::action_attach()),
        "then the action row"
    );
    assert!(
        order[2].is::<gtk::Label>() && order[3].is::<gtk::Label>() && order[4].is::<gtk::Box>(),
        "then the notes, Draft a reply's last among them"
    );
    assert!(
        !descendants::<gtk::FlowBox>(&order[5]).is_empty(),
        "then the files, under the line that counts them"
    );
    let editors = descendants::<webkit6::WebView>(&order[6]);
    assert!(!editors.is_empty(), "and the message last");
    assert_eq!(content.margin_bottom(), 0, "with nothing under it");
    assert!(
        editors[0].background_color().alpha() < f32::EPSILON,
        "drawing no background of its own (rule 5)"
    );
    pane.teardown();
}

pub(crate) fn reply(host: ComposerHost) -> ComposeContext {
    ComposeContext {
        kind: ComposeKind::Reply,
        host,
        initial_to: "recipient@example.test".to_owned(),
        initial_cc: String::new(),
        initial_bcc: String::new(),
        subject: "Re: fixture".to_owned(),
        initial_body: None,
        stored_html: None,
        quote: None,
        quote_attribution: None,
        has_quote: false,
        initial_from: Some("fixture".to_owned()),
        seeds_signature: true,
        caret: Caret::Body,
        composition: new_composition(),
        attachments_failed: false,
        moved: None,
    }
}

/// Only the pane's composer offers to pop out, as a button carrying the vendored glyph and the
/// name a screen reader reads: a composer already in a window has nowhere further to go.
pub(crate) fn only_the_panes_composer_offers_to_pop_out(window: &adw::ApplicationWindow) {
    for (host, offered) in [(ComposerHost::Pane, true), (ComposerHost::Window(7), false)] {
        let (sender, _receiver) = relm4::channel::<AppInput>();
        let pane = ComposerPane::new();
        pane.show(
            43,
            &reply(host),
            &[("fixture".to_owned(), "sender@example.test".to_owned())],
            None,
            window,
            sender,
        );
        let pop_out: Vec<gtk::Button> = descendants::<gtk::Button>(pane.widget().upcast_ref())
            .into_iter()
            .filter(|button| {
                button.tooltip_text().as_deref() == Some(l10n::action_open_in_window())
            })
            .collect();
        assert_eq!(pop_out.len(), usize::from(offered), "{host:?}");
        if let Some(button) = pop_out.first() {
            assert_eq!(button.icon_name().as_deref(), Some(icons::POP_OUT));
        }
        pane.teardown();
    }
}

/// The pane's composer draws no window controls at either end: the header bar spanning the
/// mailbox window carries them, and a second set would stand beside them. A composer in a window
/// of its own keeps both, because its bar is that window's titlebar.
pub(crate) fn only_a_composer_window_draws_the_window_controls(window: &adw::ApplicationWindow) {
    for (host, own) in [(ComposerHost::Pane, false), (ComposerHost::Window(8), true)] {
        let (sender, _receiver) = relm4::channel::<AppInput>();
        let pane = ComposerPane::new();
        pane.show(
            45,
            &reply(host),
            &[("fixture".to_owned(), "sender@example.test".to_owned())],
            None,
            window,
            sender,
        );
        let bars = descendants::<adw::HeaderBar>(pane.widget().upcast_ref());
        assert_eq!(bars.len(), 1, "{host:?}");
        assert_eq!(bars[0].shows_start_title_buttons(), own, "{host:?}");
        assert_eq!(bars[0].shows_end_title_buttons(), own, "{host:?}");
        pane.teardown();
    }
}
