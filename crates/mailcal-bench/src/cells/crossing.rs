//! The two lists a client is handed around one sync: what a host's binding layer times the
//! crossing of.

use std::path::Path;

use mailcal_app::Intent;
use mailcal_viewmodel::{MailboxListSnapshot, ViewMode};

use super::{Running, id_of};
use crate::{
    change::NEWEST_ARRIVAL,
    on_call_stack,
    store::{Failure, seed},
};

/// Pages held, so that a window of five is full after a conversation is left out of it.
const PAGES: usize = 6;

/// The threaded list of the `2013` mailbox before and after the change a sync brings, each of
/// several hundred rows. Seeds an empty `dir` on `day` (`YYYY-MM-DD`, today) and blocks until done.
///
/// # Errors
///
/// When the store cannot be seeded, or the change does not reach the list.
pub fn lists_around_a_sync(
    dir: &Path,
    day: &str,
) -> Result<(MailboxListSnapshot, MailboxListSnapshot), Failure> {
    let (dir, day) = (dir.to_owned(), day.to_owned());
    on_call_stack(move || async move {
        let change = seed(&dir, "2013", true, &day).await?.change()?;
        let running = Running::launch(&dir, false).await?;
        running.hold(PAGES).await?;
        let before = running.app.mailbox_list();
        running.server.bring(change.delivered(), Vec::new());
        running.app.dispatch(Intent::RefreshMail).await;
        running.counts.taken().await?;
        let after = running.app.mailbox_list();
        if before.mode != ViewMode::Threaded {
            return Err("the list is not of conversations".into());
        }
        if !after.rows.iter().any(|row| id_of(row) == NEWEST_ARRIVAL) {
            return Err("the change is not in the list".into());
        }
        Ok((before, after))
    })
}
