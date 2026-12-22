//! The keyring under [`crate::secrets::SecretStore`]: one item per account and one for their order.
//! What an item means, and which failure matters, is decided there.

use std::{collections::HashMap, future::Future, time::Duration};

use oo7::{Item, Keyring};
use tokio::runtime::Runtime;

use crate::host_runtime;

/// The `application` attribute every stored item is tagged with, so this app's secrets are
/// distinguishable from another's in the same keyring. It is the application id, which a re-branded
/// build changes; and must, or two builds would claim each other's items (docs/branding.md).
const APPLICATION: &str = crate::l10n::APP_ID;
const INDEX_KIND: &str = "account-index";
const ACCOUNT_KIND: &str = "account";
const NAMESPACE: &str = "namespace";

/// Which stored item is meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ItemName<'a> {
    /// The ids of the stored accounts, in the order they were added.
    Index,
    /// The config of the account with this id.
    Account(&'a str),
}

/// The named items the account store keeps, so a test can put a failing keyring under it.
///
/// Every error is a keyring that did not answer; an item that is not there is an answer.
pub(crate) trait SecretItems: Send + Sync {
    /// The value stored under `name` exactly as the keyring holds it, or `None` when there is no
    /// such item.
    fn read(&self, name: ItemName<'_>) -> Result<Option<Vec<u8>>, String>;
    /// Stores `value` under `name`, in place of the one there.
    fn write(&self, name: ItemName<'_>, value: &[u8]) -> Result<(), String>;
    /// Removes `name`. One that was not there is a success: that is the end state asked for.
    fn delete(&self, name: ItemName<'_>) -> Result<(), String>;
    /// The id of every stored account, oldest first.
    fn account_ids(&self) -> Result<Vec<String>, String>;
}

/// Secret Service, or oo7's file backend inside a sandbox.
pub(crate) struct KeyringItems {
    /// Borrowed, never owned: inside a sandbox `oo7` fetches the keyring key through the portal,
    /// and that connection is process-global, so a store that owned its runtime would kill every
    /// later portal call by failing to open ([`crate::host_runtime`]).
    runtime: &'static Runtime,
    keyring: Keyring,
    /// Which set of items this store may see, or `None` for the real one.
    ///
    /// A debug launch that connects a canned account gets its own namespace, so a sign-in made
    /// while testing is kept without ever landing among the developer's real accounts; the shape
    /// the Windows client uses. `None` adds **no** attribute at all rather than a default one:
    /// every item already in a keyring was written without it, and searching for one that carries
    /// it would match none of them, which reads as every account having vanished.
    namespace: Option<String>,
}

impl KeyringItems {
    /// Opens and unlocks the native keyring.
    pub(crate) fn open(namespace: Option<String>) -> Result<Self, String> {
        let runtime = host_runtime::shared()
            .ok_or_else(|| "no host runtime to open the keyring on".to_owned())?;
        let keyring =
            block_on_runtime(runtime, Keyring::new())?.map_err(|error| error.to_string())?;
        // `oo7` never unlocks on its own. A locked collection still answers `search_items`, but
        // every `GetSecret` on the items it returns fails: so an app started into a session
        // whose login keyring is locked (autologin, a separate keyring password, an idle lock)
        // could not read its own accounts. Unlocking here hands the ask to the desktop's keyring
        // agent instead.
        block_on_runtime(runtime, keyring.unlock())?.map_err(|error| error.to_string())?;
        Ok(Self {
            runtime,
            keyring,
            namespace,
        })
    }

    /// This store's attributes for one item.
    ///
    /// Built here rather than free-standing so the namespace cannot be forgotten at a call site:
    /// a read that dropped it would answer with the real accounts.
    fn attributes<'a>(&'a self, name: ItemName<'a>) -> HashMap<&'a str, &'a str> {
        match name {
            ItemName::Index => self.of_kind(INDEX_KIND),
            ItemName::Account(id) => {
                let mut attributes = self.of_kind(ACCOUNT_KIND);
                attributes.insert("account", id);
                attributes
            }
        }
    }

    fn of_kind<'a>(&'a self, kind: &'a str) -> HashMap<&'a str, &'a str> {
        let mut attributes = HashMap::from([("application", APPLICATION), ("kind", kind)]);
        if let Some(namespace) = &self.namespace {
            attributes.insert(NAMESPACE, namespace);
        }
        attributes
    }

    /// What a person reading their keyring sees, so a debug item is recognisable as one.
    fn label(&self, name: ItemName<'_>) -> String {
        let app = crate::l10n::app_title();
        let suffix = match name {
            ItemName::Index => "account index",
            ItemName::Account(id) => id,
        };
        match &self.namespace {
            Some(namespace) => format!("{app} ({namespace}): {suffix}"),
            None => format!("{app}: {suffix}"),
        }
    }

    fn run<F, T>(&self, future: F) -> Result<T, String>
    where
        F: Future<Output = oo7::Result<T>> + Send,
        T: Send,
    {
        block_on_runtime(self.runtime, future)?.map_err(|error| error.to_string())
    }

    /// The items carrying `attributes` that are this store's, each with all of its attributes.
    ///
    /// A search matches an item that carries more than was asked for, so one for the real accounts
    /// finds a debug namespace's too.
    async fn matching(
        &self,
        attributes: &HashMap<&str, &str>,
    ) -> oo7::Result<Vec<(Item, HashMap<String, String>)>> {
        let mut found = Vec::new();
        for item in self.keyring.search_items(attributes).await? {
            let carried = item.attributes().await?;
            if carried.get(NAMESPACE) == self.namespace.as_ref() {
                found.push((item, carried));
            }
        }
        Ok(found)
    }
}

impl SecretItems for KeyringItems {
    fn read(&self, name: ItemName<'_>) -> Result<Option<Vec<u8>>, String> {
        self.run(async {
            match self.matching(&self.attributes(name)).await?.first() {
                Some((item, _)) => Ok(Some(item.secret().await?.as_bytes().to_vec())),
                None => Ok(None),
            }
        })
    }

    fn write(&self, name: ItemName<'_>, value: &[u8]) -> Result<(), String> {
        let (label, attributes) = (self.label(name), self.attributes(name));
        self.run(self.keyring.create_item(&label, &attributes, value, true))
    }

    fn delete(&self, name: ItemName<'_>) -> Result<(), String> {
        let attributes = self.attributes(name);
        self.run(self.keyring.delete(&attributes))
    }

    /// Reads attributes and no secret, so an item whose secret cannot be read is listed too.
    fn account_ids(&self) -> Result<Vec<String>, String> {
        let mut found: Vec<(Duration, String)> = self.run(async {
            let mut found = Vec::new();
            for (item, mut carried) in self.matching(&self.of_kind(ACCOUNT_KIND)).await? {
                if let Some(id) = carried.remove("account") {
                    found.push((item.created().await?, id));
                }
            }
            Ok(found)
        })?;
        found.sort();
        Ok(found.into_iter().map(|(_, id)| id).collect())
    }
}

/// Runs a Secret Service future from both ordinary host threads and the core's Tokio workers.
/// Tokio rejects nesting one runtime's `block_on` inside another, so the rare rotation callback
/// crosses a scoped OS thread and remains synchronous before reporting persistence complete.
fn block_on_runtime<F>(runtime: &Runtime, future: F) -> Result<F::Output, String>
where
    F: Future + Send,
    F::Output: Send,
{
    if tokio::runtime::Handle::try_current().is_err() {
        return Ok(runtime.block_on(future));
    }
    std::thread::scope(|scope| {
        scope
            .spawn(move || runtime.block_on(future))
            .join()
            .map_err(|_| "secure-store runtime worker failed".to_owned())
    })
}

#[cfg(test)]
#[path = "secret_items_tests.rs"]
mod tests;
