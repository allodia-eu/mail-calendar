//! What the search chrome must put on screen, and what it must never dispatch back.
//!
//! Called from the crate's single `gtk::init` test (see [`crate::ui::mailbox::tests`]).
//!
//! A receiver here cannot be asked whether it is empty, so silence is asserted the other way: a
//! message that should not have been sent would arrive ahead of the one the test then provokes.

use adw::prelude::*;
use mailcal_bindings::{
    MailboxListSnapshot, SearchDate, SearchForm, SearchHorizon, SearchScope, SearchScopeMenu,
};

use super::{
    super::{
        super::{AppInput, search_actions::SearchInput},
        model::SearchState,
    },
    SEARCH_DELAY_MS, SearchBar,
};
use crate::ui::model::empty_mailbox;

const ALL_FOUR: [SearchScope; 4] = [
    SearchScope::CurrentFolder,
    SearchScope::Subfolders,
    SearchScope::CurrentMailbox,
    SearchScope::AllMailboxes,
];

fn snapshot(horizon: Option<SearchHorizon>, chosen: SearchScope) -> MailboxListSnapshot {
    MailboxListSnapshot {
        search_horizon: horizon,
        search_scopes: SearchScopeMenu {
            offered: ALL_FOUR.to_vec(),
            chosen,
        },
        ..empty_mailbox()
    }
}

fn plain() -> MailboxListSnapshot {
    snapshot(None, SearchScope::CurrentMailbox)
}

fn searching(query: &str) -> SearchState {
    let mut state = SearchState::default();
    state.set_query(query.to_owned());
    state
}

fn bar() -> (SearchBar, relm4::Receiver<AppInput>) {
    let (sender, receiver) = relm4::channel::<AppInput>();
    (SearchBar::new(&sender), receiver)
}

fn next(receiver: &relm4::Receiver<AppInput>) -> SearchInput {
    match receiver.recv_sync() {
        Some(AppInput::Search(input)) => input,
        other => panic!("expected a search input, got {other:?}"),
    }
}

fn children(widget: &impl IsA<gtk::Widget>) -> Vec<gtk::Widget> {
    std::iter::successors(widget.first_child(), gtk::Widget::next_sibling).collect()
}

/// The header carries the scope menu, the field and the form button as one linked item, no wider
/// than a set width, while the horizon stays over the list it describes.
pub(crate) fn the_field_sits_between_its_scope_and_its_form() {
    let (bar, _receiver) = bar();
    let parts = children(&bar.linked());
    assert_eq!(parts.len(), 3);
    assert_eq!(&parts[0], bar.scope_button().upcast_ref::<gtk::Widget>());
    assert_eq!(&parts[1], bar.entry().upcast_ref::<gtk::Widget>());
    assert_eq!(
        parts[2].tooltip_text().as_deref(),
        Some("Search options"),
        "the form opens from the end of the field"
    );
    assert!(bar.linked().has_css_class("linked"));
    assert_eq!(
        bar.widget().maximum_size(),
        super::SEARCH_MAX_WIDTH,
        "the field grows with the window up to a width, not across the header"
    );
    assert!(
        bar.widget().parent().is_none(),
        "the toolbar claims the field when the shell is assembled"
    );
    assert!(bar.details().parent().is_none());
}

/// The horizon describes a **search**, so it is on screen for one and for nothing else; and it
/// leaves again when the query does.
pub(crate) fn the_horizon_is_shown_for_a_search_and_nothing_else() {
    let (bar, _receiver) = bar();

    bar.render(&SearchState::default(), &plain());
    assert!(!bar.details().reveals_child());

    bar.render(
        &searching("quarterly"),
        &snapshot(
            Some(SearchHorizon::Months { months: 3 }),
            SearchScope::CurrentMailbox,
        ),
    );
    assert!(bar.details().reveals_child());
    assert_eq!(bar.horizon.text(), "Searching the last 3 months");

    bar.render(&SearchState::default(), &plain());
    assert!(!bar.details().reveals_child());
}

/// The scope menu is the core's: what it offers, in its order, with the scope in force named on
/// the button; and a view with fewer scopes draws fewer.
pub(crate) fn the_scope_menu_draws_the_cores_menu() {
    let (bar, _receiver) = bar();
    bar.render(
        &SearchState::default(),
        &snapshot(None, SearchScope::CurrentFolder),
    );
    let button = bar.scope_button();
    assert_eq!(button.label().as_deref(), Some("Current folder"));
    let menu = button.menu_model().expect("a scope menu");
    let names: Vec<String> = (0..menu.n_items())
        .filter_map(|at| {
            menu.item_attribute_value(at, "label", None)
                .and_then(|label| label.get::<String>())
        })
        .collect();
    assert_eq!(
        names,
        [
            "Current folder",
            "Subfolders",
            "Current mailbox",
            "All mailboxes"
        ]
    );

    let unified = MailboxListSnapshot {
        search_scopes: SearchScopeMenu {
            offered: vec![
                SearchScope::CurrentFolder,
                SearchScope::Subfolders,
                SearchScope::AllMailboxes,
            ],
            chosen: SearchScope::AllMailboxes,
        },
        ..empty_mailbox()
    };
    bar.render(&SearchState::default(), &unified);
    assert_eq!(button.label().as_deref(), Some("All mailboxes"));
    assert_eq!(button.menu_model().map(|menu| menu.n_items()), Some(3));
}

/// Every pick is sent, once; a render of the core's scope sends nothing.
pub(crate) fn a_pick_is_sent_and_a_render_is_not() {
    let (bar, receiver) = bar();
    bar.render(&SearchState::default(), &plain());
    bar.render(
        &SearchState::default(),
        &snapshot(None, SearchScope::CurrentFolder),
    );
    bar.render(&SearchState::default(), &plain());

    let button = bar.scope_button();
    let pick = |token: &str| {
        button
            .activate_action("search.scope", Some(&token.to_variant()))
            .expect("the scope action");
    };
    pick("all-mailboxes");
    pick("subfolders");
    assert!(matches!(
        next(&receiver),
        SearchInput::Scope(SearchScope::AllMailboxes)
    ));
    assert!(matches!(
        next(&receiver),
        SearchInput::Scope(SearchScope::Subfolders)
    ));
}

/// The form's Search in is the same menu, kept on the core's scope without sending it back.
pub(crate) fn the_forms_search_in_follows_the_core() {
    let (bar, receiver) = bar();
    bar.render(
        &SearchState::default(),
        &snapshot(None, SearchScope::Subfolders),
    );
    let picker = &bar.options.scope;
    assert_eq!(picker.model().map(|model| model.n_items()), Some(4));
    assert_eq!(picker.selected(), 1);

    picker.set_selected(3);
    assert!(matches!(
        next(&receiver),
        SearchInput::Scope(SearchScope::AllMailboxes)
    ));
}

/// The form opens on the core's reading of the field, once per opening: a later render leaves
/// what is typed into it alone.
pub(crate) fn the_form_is_filled_once_per_opening() {
    let (bar, _receiver) = bar();
    let mut state = SearchState::default();
    state.open_form(SearchForm {
        from: "dennis".to_owned(),
        date: SearchDate::Last7Days,
        has_attachment: true,
        ..SearchForm::default()
    });
    bar.render(&state, &plain());
    let fields = &bar.options.fields;
    assert_eq!(fields.from.text(), "dennis");
    assert_eq!(fields.date.selected(), 2);
    assert!(fields.has_files.is_active());

    fields.from.set_text("dennis, steffen");
    bar.render(&state, &plain());
    assert_eq!(fields.from.text(), "dennis, steffen");
}

/// Search sends the fields as they stand, for the core to write as a query.
pub(crate) fn the_forms_search_sends_its_fields() {
    let (bar, receiver) = bar();
    let fields = &bar.options.fields;
    fields.from.set_text("dennis");
    fields.subject.set_text("invoice");
    fields.date.set_selected(1);
    fields.search.emit_clicked();
    match next(&receiver) {
        SearchInput::SubmitForm(form) => assert_eq!(
            form,
            SearchForm {
                from: "dennis".to_owned(),
                subject: "invoice".to_owned(),
                date: SearchDate::Today,
                ..SearchForm::default()
            }
        ),
        other => panic!("expected the form, got {other:?}"),
    }
}

/// The query a submitted form stands for is written into the field once; the typing after it is
/// the person's.
pub(crate) fn a_submitted_form_fills_the_field_once() {
    let (bar, _receiver) = bar();
    let mut state = SearchState::default();
    state.fill_field("from:dennis".to_owned());
    bar.render(&state, &plain());
    assert_eq!(bar.entry().text(), "from:dennis");

    bar.entry().set_text("from:dennis invoice");
    bar.render(&state, &plain());
    assert_eq!(bar.entry().text(), "from:dennis invoice");
}

/// A render carrying a query the typing has already moved past must leave the field alone.
///
/// A search is asynchronous, and the first one is the slowest; the whole list is replaced and
/// the query runs cold; so the snapshot lands while the next character is being typed. A field
/// written from that state loses the character and puts the cursor at the front, which is where
/// every keystroke after it then lands.
pub(crate) fn a_render_behind_the_typing_leaves_the_field_alone() {
    let (bar, _receiver) = bar();
    bar.entry().set_text("quar");
    bar.entry().set_position(4);

    bar.render(&searching("qua"), &plain());

    assert_eq!(bar.entry().text(), "quar", "the field is the user's");
    assert_eq!(bar.entry().position(), 4, "and so is the cursor");
}

/// Enter runs what is typed now, and has the core remember it.
pub(crate) fn enter_submits_the_typed_query() {
    let (bar, receiver) = bar();
    bar.entry().set_text("invoice");
    bar.entry().emit_activate();
    assert!(matches!(next(&receiver), SearchInput::Submit(query) if query == "invoice"));
}

/// The recent searches are the core's list, in its order; a row picked is written into the field
/// and run, and a row's remove button forgets that search.
pub(crate) fn a_recent_search_is_picked_or_forgotten() {
    let (bar, receiver) = bar();
    let mut state = SearchState::default();
    state.set_recent(vec!["from:dennis".to_owned(), "invoice".to_owned()]);
    bar.render(&state, &plain());
    let rows = bar.recent.rows();
    assert_eq!(children(rows).len(), 2);

    let forget = rows
        .row_at_index(1)
        .and_then(|row| row.child())
        .and_then(|content| content.last_child())
        .and_then(|button| button.downcast::<gtk::Button>().ok())
        .expect("a remove button");
    assert_eq!(
        forget.tooltip_text().as_deref(),
        Some("Remove from recent searches")
    );
    forget.emit_clicked();
    assert!(matches!(next(&receiver), SearchInput::Forget(query) if query == "invoice"));

    bar.recent.step(1);
    assert!(bar.recent.pick_highlighted(bar.entry(), &bar.sender));
    assert!(matches!(next(&receiver), SearchInput::Submit(query) if query == "from:dennis"));
    assert_eq!(bar.entry().text(), "from:dennis");
}

/// Escape leaves search: the desktop's way out of a mode, and the one rule 5 asks a client for.
pub(crate) fn escape_leaves_search() {
    let (bar, receiver) = bar();
    bar.entry().set_text("quarterly");
    bar.render(&searching("quarterly"), &plain());

    bar.entry().emit_stop_search();
    assert!(matches!(next(&receiver), SearchInput::Typed(query) if query.is_empty()));
    // Emptied here rather than left for a render: this is the one moment the query changes with
    // no keystroke behind it, and nothing writes the field back afterwards.
    assert_eq!(bar.entry().text(), "");
}

/// Typing is not searching: the field waits for the typing to settle, on the beat the contract
/// names, rather than dispatching a full-text query per account per keystroke.
pub(crate) fn typing_is_debounced_on_the_contracts_beat() {
    let (bar, _receiver) = bar();
    assert_eq!(bar.entry().search_delay(), SEARCH_DELAY_MS);
}
