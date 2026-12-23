//! The keyring under [`crate::secrets::SecretStore`]: one item per account and one for their order.
//! What an item means, and which failure matters, is decided there.

use std::{collections::HashMap, future::Future, io::ErrorKind, path::PathBuf, time::Duration};

use oo7::{Item, Keyring, dbus, zbus};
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

/// What the keyring gave when asked for an item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Stored {
    /// There is no such item.
    Nothing,
    /// There is one, and the open keyring could not decrypt it: no later attempt will.
    Damaged,
    /// The value exactly as the keyring holds it.
    Value(Vec<u8>),
}

/// The accounts the keyring lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Listed {
    /// Oldest first.
    pub(crate) ids: Vec<String>,
    /// Whether it also holds at least one [`Stored::Damaged`] account, whose id it cannot tell.
    pub(crate) damaged: bool,
}

/// Why the keyring did not do what it was asked, in its own words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum KeyringError {
    /// It asked a person, who dismissed the question.
    Declined(String),
    /// Everything else, a keyring that is locked and did not ask included.
    Failed(String),
}

impl std::fmt::Display for KeyringError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::Declined(reason) | Self::Failed(reason)) = self;
        formatter.write_str(reason)
    }
}

/// `oo7` has one error for a dismissed prompt, whether it was to unlock a keyring, to make one or
/// to write to it. Only the Secret Service prompts: the file backend asks nobody once it is open.
impl From<oo7::Error> for KeyringError {
    fn from(error: oo7::Error) -> Self {
        let reason = error.to_string();
        match error {
            oo7::Error::DBus(dbus::Error::Dismissed) => Self::Declined(reason),
            _ => Self::Failed(reason),
        }
    }
}

/// The named items the account store keeps, so a test can put a failing keyring under it.
///
/// Every error is a keyring that did not answer; an item that is not there is an answer.
pub(crate) trait SecretItems: Send + Sync {
    fn read(&self, name: ItemName<'_>) -> Result<Stored, KeyringError>;
    /// Stores `value` under `name`, in place of the one there, damaged or not.
    fn write(&self, name: ItemName<'_>, value: &[u8]) -> Result<(), KeyringError>;
    /// Removes `name`, damaged or not. One that was not there is a success: that is the end state
    /// asked for.
    fn delete(&self, name: ItemName<'_>) -> Result<(), KeyringError>;
    fn account_ids(&self) -> Result<Listed, KeyringError>;
}

/// Why the keyring could not be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OpenFailure {
    pub(crate) reason: String,
    /// Whether accounts are stored in it, or may be: see [`may_hold_accounts_after`], and
    /// [`KeyringItems::may_hold_accounts`] for a keyring that stayed locked.
    pub(crate) may_hold_accounts: bool,
}

impl OpenFailure {
    fn unexplained(reason: String) -> Self {
        Self {
            reason,
            may_hold_accounts: true,
        }
    }
}

impl std::fmt::Display for OpenFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.reason)
    }
}

/// The file this app's keyring is kept in inside a sandbox, where `oo7` puts it; `None` when there
/// is none, as outside one, where the desktop's keyring is used.
pub(crate) fn keyring_file() -> Option<PathBuf> {
    let file = gtk::glib::user_data_dir().join("keyrings/default.keyring");
    (ashpd::is_sandboxed() && file.exists()).then_some(file)
}

/// Whether accounts may be stored although [`Keyring::new`] ended in `error`. `keyring_file` is
/// whether the sandbox's file is there, and `None` outside one.
///
/// `oo7` makes that file at the first write, so it answers for itself. Without one, only the
/// desktop's own answer that there is no keyring means nothing is stored.
fn may_hold_accounts_after(error: &oo7::Error, keyring_file: Option<bool>) -> bool {
    keyring_file.unwrap_or_else(|| !is_no_keyring(error))
}

/// Whether `error`, from [`Keyring::new`], says there is no keyring to read: no session bus, no
/// Secret Service on it, or none made yet. The one prompt that call can raise asks to make one.
fn is_no_keyring(error: &oo7::Error) -> bool {
    const ABSENT: [&str; 2] = [
        "org.freedesktop.DBus.Error.ServiceUnknown",
        "org.freedesktop.DBus.Error.NameHasNoOwner",
    ];
    let bus = match error {
        oo7::Error::DBus(dbus::Error::Dismissed) => return true,
        oo7::Error::DBus(
            dbus::Error::ZBus(bus) | dbus::Error::Service(dbus::ServiceError::ZBus(bus)),
        ) => bus,
        _ => return false,
    };
    match bus {
        zbus::Error::FDO(error) => matches!(
            **error,
            zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_)
        ),
        zbus::Error::MethodError(name, ..) => ABSENT.contains(&name.as_str()),
        zbus::Error::InputOutput(error) => matches!(
            error.kind(),
            ErrorKind::NotFound | ErrorKind::ConnectionRefused
        ),
        _ => false,
    }
}

/// Whether `error`, from the file backend's keyring once it is open, is about one item in it that
/// cannot be decrypted.
fn is_damaged_item(error: &oo7::Error) -> bool {
    use oo7::file::Error as File;
    matches!(error, oo7::Error::File(error) if matches!(
        **error,
        File::MacError
            | File::NoData
            | File::HashedAttributeMac(_)
            | File::GVariantDeserialization(_)
            | File::Crypto(_)
    ))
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
    pub(crate) fn open(namespace: Option<String>) -> Result<Self, OpenFailure> {
        let runtime = host_runtime::shared().ok_or_else(|| {
            OpenFailure::unexplained("no host runtime to open the keyring on".to_owned())
        })?;
        let keyring = block_on_runtime(runtime, Keyring::new())
            .map_err(OpenFailure::unexplained)?
            .map_err(|error| OpenFailure {
                reason: error.to_string(),
                may_hold_accounts: may_hold_accounts_after(
                    &error,
                    ashpd::is_sandboxed().then(|| keyring_file().is_some()),
                ),
            })?;
        // Where the desktop has no Secret portal `oo7` opens the desktop's own keyring instead,
        // which holds nothing of what is in the file.
        if matches!(keyring, Keyring::DBus(_)) && keyring_file().is_some() {
            return Err(OpenFailure::unexplained(
                "the desktop has no Secret portal to open the keyring file with".to_owned(),
            ));
        }
        let items = Self {
            runtime,
            keyring,
            namespace,
        };
        // `oo7` never unlocks on its own. A locked collection still answers `search_items`, but
        // every `GetSecret` on the items it returns fails: so an app started into a session
        // whose login keyring is locked (autologin, a separate keyring password, an idle lock)
        // could not read its own accounts. Unlocking here hands the ask to the desktop's keyring
        // agent instead.
        items
            .run(items.keyring.unlock())
            .map_err(|error| OpenFailure {
                reason: error.to_string(),
                may_hold_accounts: items.may_hold_accounts(),
            })?;
        Ok(items)
    }

    /// Whether a keyring that stayed locked holds an account, or does not say: the search is
    /// answered all the same.
    fn may_hold_accounts(&self) -> bool {
        self.run(self.keyring.search_items(&self.of_kind(ACCOUNT_KIND)))
            .map_or(true, |found| !found.is_empty())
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

    fn run<F, T>(&self, future: F) -> Result<T, KeyringError>
    where
        F: Future<Output = oo7::Result<T>> + Send,
        T: Send,
    {
        block_on_runtime(self.runtime, future)
            .map_err(KeyringError::Failed)?
            .map_err(KeyringError::from)
    }

    /// The items carrying `attributes` that are this store's, each with all of its attributes.
    async fn matching(
        &self,
        attributes: &HashMap<&str, &str>,
    ) -> oo7::Result<Vec<(Item, HashMap<String, String>)>> {
        self.own(self.keyring.search_items(attributes).await?, attributes)
            .await
    }

    /// Those of `items` that carry `attributes` and are this store's.
    ///
    /// A search matches an item that carries more than was asked for, so one for the real accounts
    /// finds a debug namespace's too.
    async fn own(
        &self,
        items: Vec<Item>,
        attributes: &HashMap<&str, &str>,
    ) -> oo7::Result<Vec<(Item, HashMap<String, String>)>> {
        let mut found = Vec::new();
        for item in items {
            let carried = item.attributes().await?;
            let asked_for = attributes
                .iter()
                .all(|(name, value)| carried.get(*name).is_some_and(|carried| carried == value));
            if asked_for && carried.get(NAMESPACE) == self.namespace.as_ref() {
                found.push((item, carried));
            }
        }
        Ok(found)
    }

    /// Removes the damaged item `attributes` name, which `oo7` neither replaces nor deletes. It is
    /// found without being decrypted, so every other damaged item stays and is still reported.
    async fn drop_damaged(&self, attributes: &HashMap<&str, &str>) -> oo7::Result<()> {
        let Keyring::File(file, _) = &self.keyring else {
            return Ok(());
        };
        if let Some(oo7::file::Keyring::Unlocked(file)) = &*file.read().await
            && let Some(index) = file.lookup_item_index(attributes).await?
        {
            file.delete_item_index(index).await?;
        }
        Ok(())
    }
}

impl SecretItems for KeyringItems {
    fn read(&self, name: ItemName<'_>) -> Result<Stored, KeyringError> {
        self.run(async {
            match self.matching(&self.attributes(name)).await {
                Ok(found) => match found.first() {
                    Some((item, _)) => Ok(Stored::Value(item.secret().await?.as_bytes().to_vec())),
                    None => Ok(Stored::Nothing),
                },
                Err(error) if is_damaged_item(&error) => Ok(Stored::Damaged),
                Err(error) => Err(error),
            }
        })
    }

    fn write(&self, name: ItemName<'_>, value: &[u8]) -> Result<(), KeyringError> {
        let (label, attributes) = (self.label(name), self.attributes(name));
        let create = || self.keyring.create_item(&label, &attributes, value, true);
        self.run(async {
            match create().await {
                Err(error) if is_damaged_item(&error) => {
                    self.drop_damaged(&attributes).await?;
                    create().await
                }
                done => done,
            }
        })
    }

    fn delete(&self, name: ItemName<'_>) -> Result<(), KeyringError> {
        let attributes = self.attributes(name);
        self.run(async {
            match self.keyring.delete(&attributes).await {
                Err(error) if is_damaged_item(&error) => {
                    self.drop_damaged(&attributes).await?;
                    self.keyring.delete(&attributes).await
                }
                done => done,
            }
        })
    }

    /// Over D-Bus this reads attributes and no secret, so an item whose secret cannot be read is
    /// listed too. The file backend decrypts every item it finds and fails over a damaged one, so
    /// there the others are picked from all it can decrypt. When an item was made only orders it.
    fn account_ids(&self) -> Result<Listed, KeyringError> {
        self.run(async {
            let accounts = self.of_kind(ACCOUNT_KIND);
            let (items, damaged) = match self.matching(&accounts).await {
                Ok(items) => (items, false),
                Err(error) if is_damaged_item(&error) => {
                    let readable = self.keyring.items().await?;
                    (self.own(readable, &accounts).await?, true)
                }
                Err(error) => return Err(error),
            };
            let mut found: Vec<(Duration, String)> = Vec::new();
            for (item, mut carried) in items {
                if let Some(id) = carried.remove("account") {
                    found.push((item.created().await.unwrap_or_default(), id));
                }
            }
            found.sort();
            Ok(Listed {
                ids: found.into_iter().map(|(_, id)| id).collect(),
                damaged,
            })
        })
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
