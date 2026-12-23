//! How many rows a list says there are. Split from the parent module for the 500-line limit.

use engine_api::{AccountId, Provider};
use mailcal_viewmodel::ViewMode;

use super::InView;
use crate::App;

impl<P: Provider> App<P> {
    /// The count a flat list reports as `total`. The build counts the rows it was handed, and a
    /// folder larger than the load window hands it a full window, so that count would read the
    /// window instead of the folder until the first `ShowMore`. When the window is full the
    /// store's own count of the folder (of each account's inbox, in the unified view) replaces
    /// it, one count per mailbox and no rows. A threaded list counts conversations, which the
    /// store has no count of, so it keeps the build's.
    pub(super) async fn uncapped_total(
        &self,
        built: usize,
        selected: Option<&AccountId>,
        folder: Option<&str>,
        accounts: &[AccountId],
        mode: ViewMode,
        in_view: &InView,
    ) -> usize {
        // Fullness is the store read's own: the cached load filled its window. Not the rows the
        // list shows, which optimistic hides thin out.
        let full = self
            .row_cache
            .lock()
            .expect("row-cache mutex poisoned")
            .as_ref()
            .filter(|cached| cached.reads(in_view.mailboxes().as_deref()))
            .is_some_and(|cached| cached.window != usize::MAX);
        if mode != ViewMode::Flat || !full {
            self.remember_full_total(in_view, None);
            return built;
        }
        let mut mailboxes = Vec::new();
        match (selected, folder) {
            (Some(account), Some(key)) => mailboxes.push((account.clone(), key.to_owned())),
            (None, _) => {
                for account in accounts {
                    if let Some(inbox) = self.inbox_key(account).await {
                        mailboxes.push((account.clone(), inbox));
                    }
                }
            }
            // The account's whole mailbox has no single folder to count.
            (Some(_), None) => return built,
        }
        let mut counted = 0usize;
        for (account, key) in mailboxes {
            let Ok(mailbox) = engine_api::MailboxId::try_from(key.as_str()) else {
                return built;
            };
            let Ok(counts) = self.engine.mailbox_counts_of(&account, &mailbox).await else {
                return built;
            };
            counted = counted.saturating_add(counts.total);
        }
        let counted = built.max(counted);
        self.remember_full_total(in_view, Some(counted));
        counted
    }

    /// Keeps `total` with the cached load it was counted for, for the live path to report.
    fn remember_full_total(&self, in_view: &InView, total: Option<usize>) {
        if let Some(cached) = self
            .row_cache
            .lock()
            .expect("row-cache mutex poisoned")
            .as_mut()
            .filter(|cached| cached.reads(in_view.mailboxes().as_deref()))
        {
            cached.full_total = total;
        }
    }
}
