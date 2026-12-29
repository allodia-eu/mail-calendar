//! Keeping the held list and pane true to the store, and drawing them.

use engine_api::{AccountId, ApiError, MailListGrouping, Provider, ProviderKey};
use mailcal_rules::{ListView, SnapshotRow};
use mailcal_viewmodel::{AccountRow, ViewMode, conversation_row, message_row};

use super::{Following, held::Held, inbox::News, out::Fed};
use crate::{
    App, PAGE, Scope,
    snapshot::{Asked, account_message},
};

impl<P: Provider> App<P> {
    /// Whether the feed draws the list `asked` names: one folder or the unified inbox, newest
    /// first and whole. A search, a filter, another order, an account's all mail and the Outbox
    /// are not fed.
    pub(crate) fn feeds(&self, asked: &Asked) -> bool {
        asked.query.is_none()
            && matches!(asked.scope, Scope::AllInboxes | Scope::Folder(_))
            && self.list_view() == ListView::default()
    }

    /// Brings the feed up to date with the store and with the list the person opened, and makes
    /// the result the one [`take`](super::out::Out::take) hands out.
    ///
    /// A read that fails leaves the list as it was, and the news, so the next catch-up
    /// asks again; `false` says so. A caller that stops waiting halfway leaves the same.
    pub(super) async fn catch_up(&self) -> bool {
        let mut following = self.list_feed.following.lock().await;
        loop {
            following.news.absorb(self.list_feed.inbox.take());
            let asked = self.asked();
            let accounts = self.account_rows().await;
            // First, so that a list that cannot be read does not keep an added account from it.
            let pane = self.follow_pane(&mut following, &accounts).await;
            self.list_feed.out().publish_pane(pane);
            if let Err(err) = self.follow(&mut following, &asked).await {
                log::warn!("mail list feed: the list could not be read: {err}");
                return false;
            }
            let fed = match &following.list {
                Some(held) => {
                    let rows = self.draw(held, &accounts).await;
                    let empty_reason = if rows.is_empty() {
                        self.why_empty(&asked.scope).await
                    } else {
                        None
                    };
                    Some(Fed {
                        rows,
                        more: held.more,
                        wanted: held.wanted,
                        empty_reason,
                    })
                }
                None => None,
            };
            following.news = News::default();
            // Another list was opened meanwhile: that one is what a host waits for.
            if self.still_asked(&asked) {
                self.list_feed.out().publish(&asked, fed);
                return true;
            }
        }
    }

    /// Reads what `following.news` and `asked` call for, and no more.
    async fn follow(&self, following: &mut Following, asked: &Asked) -> Result<(), ApiError> {
        #[cfg(test)]
        self.list_feed.fail_if_told()?;
        if !self.feeds(asked) {
            following.list = None;
            return Ok(());
        }
        let (_, in_view) = self
            .view_scope(asked.scope.account(), asked.scope.folder())
            .await;
        let mailboxes = in_view.mailboxes().unwrap_or_default();
        let news = &following.news;
        let known = following
            .list
            .take_if(|held| held.asked == *asked && held.mailboxes == mailboxes);
        let held = following
            .list
            .insert(known.unwrap_or_else(|| Held::new(asked.clone(), in_view, mailboxes)));
        // True as well when the first page was asked for and never came.
        let opened = !held.begun;

        // `None` when the pages have to be read whole: the list was opened, or more messages
        // changed than are named.
        let accounts: Vec<AccountId> = held.mailboxes.iter().map(|(id, _)| id.clone()).collect();
        let named: Option<Vec<(&AccountId, Vec<ProviderKey>)>> = accounts
            .iter()
            .map(|account| Some((account, news.of(account)?)))
            .collect();
        held.wanted = self.visible_limit();
        let (engine, grouping) = (&self.engine, grouping(asked.mode));
        if let Some(named) = named.filter(|_| !opened) {
            for (account, keys) in named.into_iter().filter(|(_, keys)| !keys.is_empty()) {
                let keys = held.with_neighbours(account, keys);
                let changes = engine
                    .mail_list_changes(&held.mailboxes, grouping, account, &keys)
                    .await?;
                held.apply(account, changes);
            }
        } else {
            let page = engine.mail_list_page(&held.mailboxes, grouping, None, held.wanted);
            held.restart(page.await?);
        }
        // Rows that left make room for the ones below them.
        while held.more && held.entries().len() < held.wanted {
            let page = engine.mail_list_page(&held.mailboxes, grouping, held.end(), PAGE);
            held.append(page.await?);
        }
        // Rows that arrived push the last ones off the page.
        held.cut();
        Ok(())
    }

    /// The rows of `held`, drawn as every list draws them.
    async fn draw(&self, held: &Held, accounts: &[AccountRow]) -> Vec<SnapshotRow> {
        let mut messages = Vec::new();
        let mut rows = Vec::new();
        for entry in held.entries() {
            let start = messages.len();
            messages.extend(
                entry
                    .members
                    .iter()
                    .map(|member| account_message(&held.in_view, accounts, member)),
            );
            rows.extend(match held.asked.mode {
                ViewMode::Threaded => conversation_row(&messages[start..]),
                ViewMode::Flat => messages[start..].first().map(message_row),
            });
        }
        self.attach_message_labels(&mut rows, &messages, accounts)
            .await;
        // The senders still to look up are asked about by the snapshot, which holds these rows
        // too, and the answer comes back as a redraw.
        drop(self.attach_photos(&mut rows));
        rows
    }
}

fn grouping(mode: ViewMode) -> MailListGrouping {
    match mode {
        ViewMode::Threaded => MailListGrouping::Conversations,
        ViewMode::Flat => MailListGrouping::Messages,
    }
}
