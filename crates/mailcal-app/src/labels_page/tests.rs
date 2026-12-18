//! Settings → Labels over fake accounts' labels: which accounts offer them, the page and what a
//! row offers, and the changes a person makes.

use std::sync::{Arc, Mutex};

use engine_api::{AccountId, Label, LabelAxis, LabelChange, LabelSupport};
use mailcal_viewmodel::labels_page::{
    LabelChangeKind, LabelDeleteNote, LabelNameProblem, LabelsKept, LabelsListState, LabelsOffer,
    LabelsResult, LabelsView,
};
use tempfile::TempDir;

use super::LabelsIntent;
use crate::{
    App, Surface,
    tests_fakes::{FakeLabels, FakeProvider, account, app_with_prefs, colour, label_id},
};

#[path = "tests_device.rs"]
mod device;
#[path = "tests_queued.rs"]
mod queued;

pub(super) fn id(text: &str) -> AccountId {
    AccountId::try_from(text).unwrap()
}

pub(super) struct Fixture {
    pub(super) app: App<FakeProvider>,
    pub(super) outlook: Arc<FakeLabels>,
    pub(super) device: Arc<FakeLabels>,
    pub(super) surfaces: Arc<Mutex<Vec<Surface>>>,
    pub(super) _dir: TempDir,
}

/// Accounts `plain` (no labels), `gmail`, `outlook` and `device` (keywords).
pub(super) fn fixture() -> Fixture {
    let palette = || vec![colour("#e74c3c", None), colour("#16a766", Some("#ffffff"))];
    let outlook = FakeLabels::categories(
        palette(),
        vec![
            Label::new(label_id(LabelAxis::Category, "work"), "work")
                .with_colour(Some(colour("#16a766", Some("#ffffff")))),
            Label::new(label_id(LabelAxis::Category, "Banking"), "Banking"),
        ],
    );
    let gmail = FakeLabels::mailboxes(
        palette(),
        vec![
            Label::new(label_id(LabelAxis::Mailbox, "L1"), "Clients"),
            Label::new(label_id(LabelAxis::Mailbox, "L2"), "Clients/Acme"),
        ],
    );
    let device = FakeLabels::keywords();
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let dir = TempDir::new().unwrap();
    let app = app_with_prefs(
        vec![
            account("plain", FakeProvider::new()),
            account(
                "outlook",
                FakeProvider::new().with_labels(Arc::clone(&outlook)),
            ),
            account("gmail", FakeProvider::new().with_labels(Arc::clone(&gmail))),
            account(
                "device",
                FakeProvider::new().with_labels(Arc::clone(&device)),
            ),
        ],
        dir.path().join("preferences.toml"),
        &surfaces,
    );
    Fixture {
        app,
        outlook,
        device,
        surfaces,
        _dir: dir,
    }
}

impl Fixture {
    /// Opens the page and runs what it queued.
    pub(super) async fn open(&self) {
        for account in ["outlook", "gmail", "device"] {
            self.app.refresh_account(&id(account)).await;
        }
        assert!(self.app.labels_intent(LabelsIntent::Opened));
        self.app.run_labels().await;
    }

    /// Shows `account`.
    pub(super) async fn show(&self, account: &str) {
        let start = self.app.labels_intent(LabelsIntent::SelectAccount {
            account: account.to_owned(),
        });
        assert!(start);
        self.app.run_labels().await;
    }

    /// Sends `intent` and runs it.
    pub(super) async fn send(&self, intent: LabelsIntent) -> LabelsView {
        assert!(self.app.labels_intent(intent), "an intent that was refused");
        self.app.run_labels().await;
        self.app.labels_page()
    }
}

pub(super) fn names(view: &LabelsView) -> Vec<&str> {
    view.labels
        .iter()
        .map(|row| row.look.name.as_str())
        .collect()
}

#[tokio::test]
async fn the_page_says_which_accounts_offer_labels_and_shows_the_first_that_does() {
    let fx = fixture();
    let before = fx.app.labels_page();
    assert_eq!(before.state, LabelsListState::Loading);
    assert_eq!(before.selected.as_deref(), Some("plain"));

    fx.open().await;

    let view = fx.app.labels_page();
    let offers: Vec<_> = view
        .accounts
        .iter()
        .map(|row| (row.account_id.as_str(), row.offer))
        .collect();
    assert_eq!(
        offers,
        [
            ("plain", LabelsOffer::NotOffered),
            ("outlook", LabelsOffer::Offered),
            ("gmail", LabelsOffer::Offered),
            ("device", LabelsOffer::Offered),
        ]
    );
    assert_eq!(view.selected.as_deref(), Some("outlook"));
    assert_eq!(view.state, LabelsListState::Listed);
    assert_eq!(names(&view), ["Banking", "work"]);
    assert!(view.can_add && !view.held && view.work.is_none());
    assert!(fx.surfaces.lock().unwrap().contains(&Surface::Labels));
}

#[tokio::test]
async fn an_account_that_offers_none_says_so() {
    let fx = fixture();
    fx.open().await;
    fx.show("plain").await;
    let view = fx.app.labels_page();
    assert_eq!(view.state, LabelsListState::NotOffered);
    assert!(view.labels.is_empty() && !view.can_add);
}

#[tokio::test]
async fn what_a_row_offers_follows_what_the_account_keeps() {
    let fx = fixture();
    fx.open().await;
    let outlook = fx.app.labels_page();
    assert_eq!(outlook.kept, LabelsKept::Account);
    assert_eq!(outlook.delete_note, LabelDeleteNote::EventsAndContacts);
    assert_eq!(outlook.colours.len(), 2);
    assert!(
        outlook
            .labels
            .iter()
            .all(|row| { row.can_rename && row.can_recolour && row.can_delete && !row.waiting })
    );

    fx.show("gmail").await;
    let gmail = fx.app.labels_page();
    assert_eq!(gmail.delete_note, LabelDeleteNote::SublabelsStay);
    assert_eq!(names(&gmail), ["Clients", "Clients/Acme"]);

    fx.show("device").await;
    let device = fx.app.labels_page();
    assert_eq!(device.kept, LabelsKept::Device);
    assert_eq!(device.delete_note, LabelDeleteNote::ForgetsDeviceName);
    assert_eq!(device.colours.len(), 10);
}

#[tokio::test]
async fn an_account_with_no_colours_to_offer_offers_no_recolour() {
    let fx = fixture();
    let bare = FakeLabels::new(
        LabelSupport::listed(
            LabelAxis::Category,
            engine_api::LabelRename::Retag,
            Vec::new(),
        ),
        vec![Label::new(label_id(LabelAxis::Category, "x"), "x")],
    );
    fx.app.remove_account(&id("device")).await;
    fx.app
        .add_account(account("bare", FakeProvider::new().with_labels(bare)))
        .await;
    fx.app.refresh_account(&id("bare")).await;
    fx.app.labels_intent(LabelsIntent::Opened);
    fx.app.run_labels().await;
    fx.show("bare").await;
    let view = fx.app.labels_page();
    assert!(view.labels[0].can_rename && !view.labels[0].can_recolour);
}

#[tokio::test]
async fn a_new_label_is_sent_to_the_account_and_listed() {
    let fx = fixture();
    fx.open().await;
    let view = fx
        .send(LabelsIntent::Create {
            name: "Receipts".into(),
            colour: Some("#e74c3c".into()),
        })
        .await;

    let sent = fx.outlook.held().changes.clone();
    assert!(matches!(
        sent.as_slice(),
        [LabelChange::Create { name, colour: Some(colour) }]
            if name == "Receipts" && colour.background.to_string() == "#e74c3c"
    ));
    assert_eq!(names(&view), ["Banking", "Receipts", "work"]);
    let outcome = view.outcome.unwrap();
    assert_eq!(outcome.change, LabelChangeKind::Create);
    assert_eq!(outcome.result, LabelsResult::Done);
    assert!(outcome.transient);
    assert!(
        !outcome.from_picker,
        "the page asked for it, not the picker"
    );
}

#[tokio::test]
async fn a_name_that_may_not_be_given_is_refused_before_anything_is_sent() {
    let fx = fixture();
    fx.open().await;
    assert_eq!(
        fx.app.label_name_check("outlook", "WORK", None),
        Err(LabelNameProblem::Taken)
    );
    assert_eq!(fx.app.label_name_check("outlook", "Receipts", None), Ok(()));

    let view = fx
        .send(LabelsIntent::Create {
            name: "WORK".into(),
            colour: None,
        })
        .await;

    assert_eq!(fx.outlook.held().changes, []);
    assert_eq!(
        view.outcome.clone().unwrap().result,
        LabelsResult::Refused(LabelNameProblem::Taken)
    );
    assert!(!view.outcome.unwrap().transient);
}

#[tokio::test]
async fn the_apps_own_category_names_are_refused() {
    let fx = fixture();
    fx.open().await;
    assert_eq!(
        fx.app
            .label_name_check("outlook", "Writing assistant", None),
        Err(LabelNameProblem::Reserved)
    );
    assert_eq!(
        fx.app.label_name_check("outlook", "schrijfassistent", None),
        Err(LabelNameProblem::Reserved)
    );
}

#[tokio::test]
async fn a_rename_that_only_changes_case_is_refused_on_microsoft_and_allowed_on_gmail() {
    let fx = fixture();
    fx.open().await;
    assert_eq!(
        fx.app
            .label_name_check("outlook", "WORK", Some("category:work")),
        Err(LabelNameProblem::CaseOnly)
    );
    fx.show("gmail").await;
    assert_eq!(
        fx.app
            .label_name_check("gmail", "CLIENTS", Some("mailbox:L1")),
        Ok(())
    );
}

#[tokio::test]
async fn a_rename_gives_microsofts_label_its_new_id() {
    let fx = fixture();
    fx.open().await;
    let view = fx
        .send(LabelsIntent::Rename {
            label: "category:work".into(),
            name: "Job".into(),
        })
        .await;
    assert_eq!(names(&view), ["Banking", "Job"]);
    assert_eq!(view.labels[1].look.id, "category:Job");
    assert_eq!(view.outcome.unwrap().result, LabelsResult::Done);
}

#[tokio::test]
async fn a_rename_keeps_a_gmail_labels_id() {
    let fx = fixture();
    fx.open().await;
    fx.show("gmail").await;
    let view = fx
        .send(LabelsIntent::Rename {
            label: "mailbox:L1".into(),
            name: "Customers".into(),
        })
        .await;
    let renamed = view
        .labels
        .iter()
        .find(|row| row.look.id == "mailbox:L1")
        .unwrap();
    assert_eq!(renamed.look.name, "Customers");
}

#[tokio::test]
async fn a_recolour_uses_one_of_the_accounts_colours_and_no_other() {
    let fx = fixture();
    fx.open().await;
    let view = fx
        .send(LabelsIntent::Recolour {
            label: "category:Banking".into(),
            colour: Some("#16a766".into()),
        })
        .await;
    let banking = &view.labels[0];
    assert_eq!(banking.look.colour.as_deref(), Some("#16a766"));

    assert!(!fx.app.labels_intent(LabelsIntent::Recolour {
        label: "category:work".into(),
        colour: Some("#123456".into()),
    }));
    let none = fx
        .send(LabelsIntent::Recolour {
            label: "category:Banking".into(),
            colour: None,
        })
        .await;
    assert!(!none.labels[0].look.coloured);
}

#[tokio::test]
async fn a_delete_removes_the_label_and_a_label_that_is_gone_says_so() {
    let fx = fixture();
    fx.open().await;
    let view = fx
        .send(LabelsIntent::Delete {
            label: "category:Banking".into(),
        })
        .await;
    assert_eq!(names(&view), ["work"]);
    assert!(matches!(
        fx.outlook.held().changes.as_slice(),
        [LabelChange::Delete { .. }]
    ));

    // Gone elsewhere after the page read it, and stored by a sync that lands while the rename
    // waits its turn: the write finds it gone.
    fx.outlook.changed_elsewhere(Vec::new());
    assert!(fx.app.labels_intent(LabelsIntent::Rename {
        label: "category:work".into(),
        name: "Job".into(),
    }));
    fx.app.refresh_account(&id("outlook")).await;
    fx.app.run_labels().await;
    let view = fx.app.labels_page();
    assert_eq!(
        names(&view),
        Vec::<&str>::new(),
        "the page has read the account again"
    );
    assert_eq!(view.outcome.unwrap().result, LabelsResult::ChangedElsewhere);
}

#[tokio::test]
async fn an_intent_that_names_no_label_does_nothing() {
    let fx = fixture();
    fx.open().await;
    assert!(!fx.app.labels_intent(LabelsIntent::Delete {
        label: "category:nope".into()
    }));
    assert_eq!(fx.outlook.held().changes, []);
}

/// The page opened before an account's first sync is drawn again when that sync stores the
/// account's labels: nothing else would tell it, and it would say the account has none until
/// Refresh.
#[tokio::test]
async fn labels_a_sync_stores_reach_a_page_opened_before_it() {
    let fx = fixture();
    assert!(fx.app.labels_intent(LabelsIntent::Opened));
    fx.app.run_labels().await;
    let before = fx.app.labels_page();
    assert_eq!(before.selected.as_deref(), Some("outlook"), "{before:?}");
    assert_eq!(names(&before), Vec::<&str>::new());

    fx.app.refresh_account(&id("outlook")).await;
    fx.app.run_labels().await;

    assert_eq!(names(&fx.app.labels_page()), ["Banking", "work"]);
}
