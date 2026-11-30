//! Settings → Automatic replies as it is put together: the form free while nothing runs; while a
//! change is written its fields held and Save running; Refresh running while the reply is read; a
//! field the account cannot hold absent; and the page reached from a host.

use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use mailcal_viewmodel::automatic_replies as vm;

use super::{
    AutomaticRepliesFailure, AutomaticRepliesIntent, AutomaticRepliesState, AutomaticReplyAudience,
    AutomaticReplyBody, AutomaticReplyRefusal, convert::page,
};
use crate::{
    ControlState, Intent, LogLevel, MailcalApp, Surface,
    tests::{ChannelObserver, NullLogger, RecordingCredentialStore, RecordingStoreHandle},
};

const FREE: ControlState = ControlState {
    enabled: true,
    running: false,
};
const HELD: ControlState = ControlState {
    enabled: false,
    running: false,
};
const RUNNING: ControlState = ControlState {
    enabled: false,
    running: true,
};

fn form(changed: bool) -> vm::ReplyFormView {
    vm::ReplyFormView {
        enabled: true,
        sending_now: false,
        window: Some(vm::ReplyWindow::EitherEnd),
        start: vm::ReplyMomentView {
            date: Some("2026-07-01".to_owned()),
            time: Some("09:30".to_owned()),
        },
        end: vm::ReplyMomentView {
            date: None,
            time: None,
        },
        subject: Some("Away".to_owned()),
        message: vm::ReplyMessageView {
            body: vm::ReplyBody::Html("<p>Back soon.</p>".to_owned()),
            preview: "Back soon.".to_owned(),
            seed: 7,
        },
        audience: vm::ReplyAudienceView::Everyone,
        audiences: vec![vm::ReplyAudienceView::Everyone],
        changed,
        refusal: None,
        can_save: changed,
    }
}

fn view(form: vm::ReplyFormView, work: Option<vm::ReplyWork>) -> vm::AutomaticRepliesView {
    let writing = matches!(work, Some(vm::ReplyWork::Writing(_)));
    vm::AutomaticRepliesView {
        accounts: vec![vm::ReplyAccountRow {
            account_id: "acct".to_owned(),
            email: "me@example.org".to_owned(),
            offer: vm::ReplyOffer::Offered,
        }],
        selected: Some("acct".to_owned()),
        state: vm::ReplyListState::Read,
        picker_held: writing || form.changed,
        form: Some(form),
        work,
        fields_held: writing,
        held: work.is_some(),
        read_failed: None,
        outcome: None,
    }
}

#[test]
fn every_control_is_free_while_nothing_runs_and_save_waits_for_a_change() {
    let page = page(view(form(false), None), None);
    let form = page.form.unwrap();
    assert_eq!(form.switch, FREE);
    assert_eq!(form.message.control, FREE);
    assert_eq!(form.start.unwrap().time.as_deref(), Some("09:30"));
    assert_eq!(
        form.message.body,
        AutomaticReplyBody::Html {
            html: "<p>Back soon.</p>".to_owned()
        }
    );
    assert_eq!(form.message.seed, 7);
    assert_eq!(form.message.preview, "Back soon.");
    assert_eq!(form.save, HELD, "nothing to save yet");
    assert_eq!(form.discard, None);
    assert_eq!(form.audience, None, "one audience is nothing to choose");
    assert_eq!(page.refresh, FREE);
    assert_eq!(page.picker, FREE);
}

#[test]
fn a_change_offers_save_and_discard_and_holds_the_picker() {
    let page = page(view(form(true), None), None);
    let form = page.form.unwrap();
    assert_eq!(form.save, FREE);
    assert_eq!(form.discard, Some(FREE));
    assert_eq!(page.picker, HELD);
}

#[test]
fn while_a_save_runs_the_fields_are_held_and_save_runs() {
    let saving = Some(vm::ReplyWork::Writing(vm::ReplyChangeKind::Save));
    let page = page(view(form(true), saving), None);
    let form = page.form.unwrap();
    assert_eq!(form.save, RUNNING);
    assert_eq!(form.switch, HELD);
    assert_eq!(form.subject.unwrap().control, HELD);
    assert_eq!(form.discard, Some(HELD));
    assert_eq!(page.refresh, HELD);
}

#[test]
fn while_the_reply_is_read_refresh_runs_and_the_fields_stay_free() {
    let page = page(view(form(false), Some(vm::ReplyWork::Reading)), None);
    assert_eq!(page.refresh, RUNNING);
    assert_eq!(page.form.unwrap().message.control, FREE);
}

#[test]
fn a_field_the_account_cannot_hold_is_absent_and_a_refusal_waits_for_a_change() {
    let mut least = form(false);
    least.window = None;
    least.subject = None;
    least.refusal = Some(vm::ReplyRefusal::NotHeld);
    let shown = page(view(least.clone(), None), None).form.unwrap();
    assert_eq!((shown.start, shown.end, shown.subject), (None, None, None));
    assert_eq!(shown.refusal, None, "said once the form was changed");

    least.changed = true;
    least.audiences = vec![
        vm::ReplyAudienceView::Everyone,
        vm::ReplyAudienceView::Contacts,
    ];
    let shown = page(view(least, None), None).form.unwrap();
    assert_eq!(shown.refusal, Some(AutomaticReplyRefusal::NotHeld));
    let picker = shown.audience.expect("two audiences are a choice");
    assert_eq!(
        picker.offered,
        [
            AutomaticReplyAudience::Everyone,
            AutomaticReplyAudience::Contacts
        ]
    );
}

#[test]
fn a_host_reaches_the_page_and_its_opening_signals_it() {
    let (tx, rx) = mpsc::channel();
    let dir = crate::tests::temp_data_dir("automatic-replies-page");
    let app = MailcalApp::new_accounts(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        Vec::new(),
        dir.to_string_lossy().into_owned(),
        "Etc/UTC".to_owned(),
        crate::analytics::test_device(),
        Box::new(RecordingStoreHandle(Arc::new(
            RecordingCredentialStore::default(),
        ))),
    )
    .expect("the app boots");

    app.automatic_replies_page_opened();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !rx
        .try_iter()
        .any(|surface| matches!(surface, Surface::AutomaticReplies))
    {
        assert!(Instant::now() < deadline, "the page was never signalled");
        std::thread::sleep(Duration::from_millis(5));
    }
    app.dispatch(Intent::AutomaticReplies {
        intent: AutomaticRepliesIntent::TurnOff {
            account: "nobody".to_owned(),
        },
    });
    app.app_returned_to_foreground();

    let page = app.automatic_replies_page();
    assert_eq!(page.accounts, []);
    assert_eq!(page.selected, None);
    assert_eq!(page.state, AutomaticRepliesState::NoAccounts);
    assert_eq!(page.form, None);
}

#[test]
fn a_read_that_failed_after_one_succeeded_keeps_the_form_beside_why() {
    let mut failed = view(form(true), None);
    failed.read_failed = Some(vm::ReplyFailure::Unreachable);
    let page = page(failed, None);
    assert_eq!(page.state, AutomaticRepliesState::Read);
    assert_eq!(page.read_failed, Some(AutomaticRepliesFailure::Unreachable));
    let form = page.form.expect("the form stays");
    assert_eq!((form.save, form.discard), (FREE, Some(FREE)));
    assert_eq!(page.refresh, FREE, "Try again");
}
