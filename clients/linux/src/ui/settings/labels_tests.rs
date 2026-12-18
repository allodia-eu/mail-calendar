//! What Settings → Labels draws from the core's page, and what each control asks for.
//!
//! Asserted on the rendered widgets and called from the crate's single `gtk::init` test (see
//! [`crate::ui::mailbox::tests`]).

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{
    ControlState, LabelChangeKind, LabelDeleteNote, LabelLook, LabelRow, LabelsAccount,
    LabelsIntent, LabelsKept, LabelsListState, LabelsOffer, LabelsOutcome, LabelsPage,
    LabelsResult, LabelsWork, Swatch,
};

use super::page::{self, Actions};
use crate::{
    l10n,
    ui::{
        controls::tests::spins,
        label_words,
        mailbox::tests::{every_row_belongs_to_a_list, rendered_labels},
    },
};

pub(crate) fn all() {
    the_picker_lists_every_account_and_a_pick_selects_it();
    each_state_of_the_selected_account_is_drawn();
    a_label_draws_exactly_the_controls_it_offers_and_each_asks_about_it();
    a_label_waiting_for_its_account_says_so_and_a_new_one_is_listed_by_name();
    where_this_device_keeps_the_names_the_page_says_so();
    only_a_lasting_outcome_takes_a_line_on_the_page();
}

const FREE: ControlState = ControlState {
    enabled: true,
    running: false,
};
const HELD: ControlState = ControlState {
    enabled: false,
    running: false,
};

type Asked = Rc<RefCell<Vec<String>>>;

fn actions(asked: &Asked) -> Actions {
    let say = |what: &'static str| {
        let asked = asked.clone();
        Rc::new(move |label: String| asked.borrow_mut().push(format!("{what} {label}")))
            as Rc<dyn Fn(String)>
    };
    let (send, create) = (asked.clone(), asked.clone());
    Actions {
        send: Rc::new(move |intent: LabelsIntent| {
            send.borrow_mut().push(format!("{intent:?}"));
        }),
        create: Rc::new(move || create.borrow_mut().push("new".to_owned())),
        rename: say("rename"),
        recolour: say("recolour"),
        delete: say("delete"),
    }
}

fn swatch() -> Swatch {
    Swatch {
        background: "#eeeeee".to_owned(),
        text: "#111111".to_owned(),
        border: "#cccccc".to_owned(),
    }
}

fn label(id: &str, name: &str) -> LabelRow {
    LabelRow {
        look: LabelLook {
            id: id.to_owned(),
            name: name.to_owned(),
            coloured: true,
            colour: Some("#aabbcc".to_owned()),
            light: swatch(),
            dark: swatch(),
        },
        waiting: false,
        rename: Some(FREE),
        recolour: Some(FREE),
        delete: Some(FREE),
    }
}

fn page(state: LabelsListState) -> LabelsPage {
    let account = |id: &str, offer| LabelsAccount {
        account_id: id.to_owned(),
        email: format!("{id}@test.local"),
        offer,
    };
    LabelsPage {
        accounts: vec![
            account("ada", LabelsOffer::Offered),
            account("grace", LabelsOffer::NotOffered),
        ],
        selected: Some("ada".to_owned()),
        picker: FREE,
        refresh: FREE,
        state,
        labels: Vec::new(),
        creating: Vec::new(),
        add: Some(FREE),
        colours: Vec::new(),
        max_name_len: None,
        kept: LabelsKept::Account,
        delete_note: LabelDeleteNote::Plain,
        work: None,
        outcome: None,
    }
}

fn drawn(page: &LabelsPage) -> (gtk::Box, Asked) {
    let asked = Asked::default();
    let actions = actions(&asked);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page::picker(&body, page, &actions);
    page::outcome(&body, page.outcome.as_ref());
    page::list(&body, page, &actions);
    every_row_belongs_to_a_list(body.upcast_ref());
    (body, asked)
}

fn find(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if widget.widget_name() == name {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(next) = child {
        if let Some(found) = find(&next, name) {
            return Some(found);
        }
        child = next.next_sibling();
    }
    None
}

fn named<T: IsA<gtk::Widget>>(root: &gtk::Box, name: &str) -> Option<T> {
    find(root.upcast_ref(), name).and_then(|widget| widget.downcast().ok())
}

fn shows(root: &gtk::Box, text: &str) -> bool {
    rendered_labels(root.upcast_ref())
        .iter()
        .any(|shown| shown.contains(text))
}

fn the_picker_lists_every_account_and_a_pick_selects_it() {
    let (body, asked) = drawn(&page(LabelsListState::Listed));
    let picker = named::<adw::ComboRow>(&body, "labels-account").expect("the picker");
    let labels = picker
        .model()
        .and_downcast::<gtk::StringList>()
        .expect("strings");
    assert_eq!(labels.string(0).as_deref(), Some("ada@test.local"));
    assert_eq!(
        labels.string(1).map(|label| label.to_string()),
        Some(format!(
            "grace@test.local · {}",
            l10n::labels_offer_not_offered()
        ))
    );
    assert!(asked.borrow().is_empty(), "drawing asked for nothing");
    picker.set_selected(1);
    assert_eq!(
        *asked.borrow(),
        [format!(
            "{:?}",
            LabelsIntent::SelectAccount {
                account: "grace".to_owned()
            }
        )]
    );
    named::<gtk::Button>(&body, "labels-refresh")
        .expect("Refresh")
        .emit_clicked();
    assert_eq!(
        asked.borrow().last(),
        Some(&format!("{:?}", LabelsIntent::Refresh))
    );

    let mut held = page(LabelsListState::Listed);
    held.picker = HELD;
    let (body, _) = drawn(&held);
    assert!(
        !named::<adw::ComboRow>(&body, "labels-account")
            .expect("picker")
            .is_sensitive()
    );
}

fn each_state_of_the_selected_account_is_drawn() {
    let mut none = page(LabelsListState::NoAccounts);
    none.accounts.clear();
    none.selected = None;
    let (body, _) = drawn(&none);
    assert!(shows(&body, l10n::labels_no_accounts()));
    assert!(named::<adw::ComboRow>(&body, "labels-account").is_none());

    let (body, _) = drawn(&page(LabelsListState::Loading));
    assert!(shows(&body, l10n::labels_loading()) && spins(&body));
    assert!(named::<gtk::Button>(&body, "labels-new").is_none());
    for (state, said) in [
        (LabelsListState::NotConnected, l10n::labels_not_connected()),
        (LabelsListState::NotOffered, l10n::labels_not_offered()),
    ] {
        let (body, _) = drawn(&page(state));
        assert!(shows(&body, said));
        assert!(named::<gtk::Button>(&body, "labels-new").is_none());
    }

    let (body, asked) = drawn(&page(LabelsListState::Failed));
    assert!(shows(&body, l10n::labels_read_failed()));
    named::<gtk::Button>(&body, "labels-try-again")
        .expect("Try again")
        .emit_clicked();
    assert_eq!(*asked.borrow(), [format!("{:?}", LabelsIntent::Refresh)]);

    let (body, asked) = drawn(&page(LabelsListState::Listed));
    assert!(shows(&body, l10n::labels_empty()));
    named::<gtk::Button>(&body, "labels-new")
        .expect("New label")
        .emit_clicked();
    assert_eq!(*asked.borrow(), ["new"]);
    let mut no_add = page(LabelsListState::Listed);
    no_add.add = None;
    let (body, _) = drawn(&no_add);
    assert!(named::<gtk::Button>(&body, "labels-new").is_none());
}

fn a_label_draws_exactly_the_controls_it_offers_and_each_asks_about_it() {
    let mut listed = page(LabelsListState::Listed);
    let mut bare = label("keyword:later", "later");
    bare.recolour = None;
    bare.delete = None;
    listed.labels = vec![label("category:Work", "Work"), bare];
    let (body, asked) = drawn(&listed);
    assert!(shows(&body, "Work") && shows(&body, "later"));
    for control in ["colour", "rename", "delete"] {
        assert!(
            named::<gtk::Button>(&body, &format!("labels-category:Work-{control}")).is_some(),
            "{control}"
        );
    }
    assert!(named::<gtk::Button>(&body, "labels-keyword:later-rename").is_some());
    assert!(named::<gtk::Button>(&body, "labels-keyword:later-colour").is_none());
    assert!(named::<gtk::Button>(&body, "labels-keyword:later-delete").is_none());
    for control in ["colour", "rename", "delete"] {
        named::<gtk::Button>(&body, &format!("labels-category:Work-{control}"))
            .expect("control")
            .emit_clicked();
    }
    assert_eq!(
        *asked.borrow(),
        [
            "recolour category:Work",
            "rename category:Work",
            "delete category:Work"
        ]
    );
    let mut held = page(LabelsListState::Listed);
    let mut work = label("category:Work", "Work");
    work.delete = Some(HELD);
    held.labels = vec![work];
    let (body, _) = drawn(&held);
    assert!(
        !named::<gtk::Button>(&body, "labels-category:Work-delete")
            .expect("delete")
            .is_sensitive()
    );
}

fn a_label_waiting_for_its_account_says_so_and_a_new_one_is_listed_by_name() {
    let mut listed = page(LabelsListState::Listed);
    let mut waiting = label("category:Work", "Work");
    waiting.waiting = true;
    waiting.rename = Some(HELD);
    listed.labels = vec![waiting];
    listed.creating = vec!["Receipts".to_owned()];
    listed.work = Some(LabelsWork::Writing {
        change: LabelChangeKind::Create,
    });
    let (body, _) = drawn(&listed);
    assert!(shows(&body, "Receipts"));
    assert!(shows(&body, l10n::labels_waiting()) && spins(&body));
    assert!(!shows(&body, l10n::labels_empty()));
}

fn where_this_device_keeps_the_names_the_page_says_so() {
    let mut device = page(LabelsListState::Listed);
    device.kept = LabelsKept::Device;
    let (body, _) = drawn(&device);
    assert!(shows(&body, l10n::labels_kept_on_device()));
    let (body, _) = drawn(&page(LabelsListState::Listed));
    assert!(!shows(&body, l10n::labels_kept_on_device()));
}

fn only_a_lasting_outcome_takes_a_line_on_the_page() {
    let came_to = |result, transient| LabelsOutcome {
        serial: 3,
        change: LabelChangeKind::Rename,
        result,
        transient,
        from_picker: false,
    };
    let mut shown = page(LabelsListState::Listed);
    shown.outcome = Some(came_to(LabelsResult::NameTaken, false));
    let (body, _) = drawn(&shown);
    assert!(shows(
        &body,
        &label_words::outcome(&shown.outcome.expect("outcome"))
    ));
    let mut toast = page(LabelsListState::Listed);
    toast.outcome = Some(came_to(LabelsResult::Done, true));
    let (body, _) = drawn(&toast);
    assert!(!shows(&body, l10n::labels_outcome_renamed()), "a toast");
}
