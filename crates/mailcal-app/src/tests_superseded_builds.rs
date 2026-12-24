//! Two builds of the list at once: what an older one may still do to the list a newer one, or
//! another folder's, has taken over. An older build is run here to its end after the newer, with
//! what it read when it began.

use super::long_conversations::{conversations, has_more, opened};
use crate::{
    Intent, MIN_LOAD_WINDOW,
    tests_fakes::{message, open_folder},
};

/// The list still has to add a row for a press on "more" when another folder's late build ends.
#[tokio::test]
async fn a_late_build_of_a_folder_left_does_not_use_up_a_step() {
    let mut messages = conversations(&[2_600, 1, 1]);
    messages.push(message("c1", "archive", "Archived report"));
    let app = opened(messages).await;
    app.dispatch(open_folder("acct-1", "archive")).await;
    let left = app.asked();
    app.dispatch(open_folder("acct-1", "a")).await;
    assert_eq!(app.mailbox_list().rows.len(), 1);

    app.grow_window();
    app.rebuild_snapshot_for(&left).await;
    app.rebuild_snapshot().await;

    assert_eq!(app.mailbox_list().rows.len(), 3);
}

/// Nor does a sync's rebuild that began before the press and ends after it.
#[tokio::test]
async fn an_earlier_build_of_the_same_list_does_not_use_up_a_step() {
    let app = opened(conversations(&[2_600, 1, 1])).await;
    let earlier = app.begin_build();

    app.grow_window();
    let epoch = app.list_epoch();
    assert!(app.finish_build(epoch, earlier, 1, true), "it is shown");
    app.rebuild_snapshot().await;

    assert_eq!(app.mailbox_list().rows.len(), 3);
}

/// The same folder opened again is a list that starts at its top: the build of the one before
/// must not have it read as deep as that one went.
#[tokio::test]
async fn a_superseded_build_does_not_deepen_the_list_that_replaced_it() {
    let app = opened(conversations(&[1; 700])).await;
    // With its whole first load archived, any build of the folder reads further.
    let account = engine_api::AccountId::try_from("acct-1").unwrap();
    let gone: Vec<_> = (0..MIN_LOAD_WINDOW)
        .map(|index| engine_api::ProviderKey::new(format!("m{index:05}")).unwrap())
        .collect();
    app.hide_rows(&account, &gone).await;
    let earlier = app.asked();
    let shown = app.mailbox_list();

    app.reset_window();
    app.rebuild_snapshot_for(&earlier).await;

    assert_eq!(app.load_window(), MIN_LOAD_WINDOW);
    assert!(!app.deepen_load(earlier.epoch, 10_000));
    assert_eq!(app.load_window(), MIN_LOAD_WINDOW);
    assert_eq!(app.mailbox_list(), shown, "and it is not shown");
}

/// A sync's rebuild begun before a step on the list and finished after it would take the step's
/// rows away again.
#[tokio::test]
async fn an_older_build_does_not_replace_a_newer_one() {
    let app = opened(conversations(&[1; 300])).await;
    let (epoch, older) = (app.list_epoch(), app.begin_build());

    app.dispatch(Intent::ShowMore).await;

    let list = app.mailbox_list();
    assert!(list.rows.len() < 300 && has_more(&list));
    assert!(!app.finish_build(epoch, older, 100, true));
    assert!(app.finish_build(epoch, app.begin_build(), 200, true));
}
