//! The organiser's row carries the name the account sends under, as the event editor does.

use super::{asked, required, rig, row};

#[tokio::test]
async fn the_organiser_row_is_named_as_the_account_sends() {
    let rig = rig().await;
    rig.app.store_sender_name("work", "Eva Jansen");
    let grid = asked(&rig, vec![required("ada@x.test")]).await;

    let organiser = row(&grid, "me@work.local");
    assert_eq!(organiser.name.as_deref(), Some("Eva Jansen"));
    assert_eq!(row(&grid, "ada@x.test").name, None);
}

#[tokio::test]
async fn an_account_without_a_name_leaves_the_organiser_as_the_address() {
    let rig = rig().await;
    let grid = asked(&rig, vec![required("ada@x.test")]).await;

    assert_eq!(row(&grid, "me@work.local").name, None);
}
