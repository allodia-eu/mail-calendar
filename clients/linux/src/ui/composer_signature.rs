//! The composer's signature half: what a draft opens with, what happens when the sender changes,
//! and the per-message override.
//!
//! The three pure rules; which slot a kind seeds from, the resolution precedence, and the seed
//! payload; are free functions so the crate's test suite can pin them without a window, the same
//! split Apple, Android and Windows make. All three are silent when wrong: a mis-mapped slot sends
//! the reply signature on a new message and nobody notices until a recipient mentions it; a
//! resolution that ignores an explicit choice undoes a deliberate act on send; and a seed payload
//! with the wrong key names reaches `setComposerSignature` as an object with no `body_html`, which
//! the editor reads as "remove the signature", so the message simply goes out without one.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

use adw::prelude::*;
use gtk::{gio, glib};
use mailcal_bindings::{MailcalApp, MovedSignature, SignatureBody, SignatureSlotKind};
use serde_json::json;
use webkit6::prelude::WebViewExt;

use super::{
    choice_menu::{self, Choice, ChoiceSection},
    composer_model::ComposeKind,
};
use crate::l10n;

/// What signature this one message carries, when the user has said so explicitly.
///
/// **The absence of a choice**; the state a composer opens in; means FOLLOW THE ACCOUNT: it
/// re-resolves whenever the From picker changes, which is what a user who never touched the picker
/// expects, their work signature when sending from work. Once they do pick, the choice sticks even
/// across a From change: they chose it *for this message*, and silently replacing it would undo a
/// deliberate act. (Outlook re-swaps regardless; it is its most complained-about composer
/// behaviour.)
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SignatureChoice {
    /// The picker's **None**: an explicit "no signature on this message", which is not the same
    /// as having made no choice.
    NoSignature,
    /// This signature, by id.
    Named(String),
}

/// Which of the account's two slots a composer opened for `kind` seeds from.
///
/// A reply, a reply-all and a forward share one slot (Outlook's grouping): all three continue an
/// existing message, and splitting them produces a setting nobody sets.
pub(super) fn signature_slot(kind: ComposeKind) -> SignatureSlotKind {
    match kind {
        ComposeKind::New => SignatureSlotKind::NewMessage,
        ComposeKind::Reply | ComposeKind::ReplyAll | ComposeKind::Forward => {
            SignatureSlotKind::ReplyForward
        }
    }
}

/// The signature on this message right now: the user's explicit choice if they made one, else
/// whatever `account` assigns for this `kind`.
///
/// The two lookups are passed in rather than read from the core here, so this stays testable; and
/// they run on every call rather than being cached, because an assignment can change under an open
/// composer.
pub(super) fn resolve(
    choice: Option<&SignatureChoice>,
    account: Option<&str>,
    kind: ComposeKind,
    for_account: impl Fn(&str, SignatureSlotKind) -> Option<SignatureBody>,
    by_id: impl Fn(&str) -> Option<SignatureBody>,
) -> Option<SignatureBody> {
    match choice {
        None => account.and_then(|account| for_account(account, signature_slot(kind))),
        Some(SignatureChoice::NoSignature) => None,
        Some(SignatureChoice::Named(id)) => by_id(id),
    }
}

/// The `setComposerSignature` argument: the shape the Rust composer's `Block::Signature`
/// round-trips, so what the editor hands back on submit is what the core already understands.
/// `null` for no signature, which the editor seam reads as "remove the region".
pub(super) fn signature_seed(body: Option<&SignatureBody>) -> String {
    body.map_or_else(
        || "null".to_owned(),
        |body| json!({ "body_html": body.body_html, "body_plain": body.body_plain }).to_string(),
    )
}

/// The composer's live signature control: the action-bar menu, and the swap that follows the
/// sender.
pub(super) struct SignatureControl {
    app: Arc<MailcalApp>,
    kind: ComposeKind,
    /// The From picker's rows, in its own order, so a selected index names an account id.
    accounts: Vec<String>,
    from: gtk::DropDown,
    editor: webkit6::WebView,
    /// The library's ids and names, which the menu lists: read when the composer opens and again
    /// for each read of the library the core signals. The **bodies** are never cached: those are
    /// resolved on every seed and every swap.
    library: RefCell<Vec<(String, String)>>,
    /// The last read of the library followed, `None` until the first.
    read: Cell<Option<u64>>,
    choice: RefCell<Option<SignatureChoice>>,
    /// The id currently in force, or `""` for none, which the menu checks. Derived from the
    /// resolution on every apply, never stored on the items.
    action: gio::SimpleAction,
    button: gtk::MenuButton,
    /// Whether the bundle has parsed. A `window.setComposerSignature` sent before that lands on an
    /// undefined function and `evaluate_javascript` reports nothing, so a swap that raced the load
    /// would be silently dropped.
    ready: Cell<bool>,
}

impl SignatureControl {
    /// Builds the control, or `None` with no core to ask.
    ///
    /// An empty library hides the picker, as on every other platform: a menu whose only entry is
    /// "None" tells the user nothing. It appears once a signature is written.
    pub(super) fn new(
        app: Option<&Arc<MailcalApp>>,
        kind: ComposeKind,
        accounts: &[(String, String)],
        from: &gtk::DropDown,
        editor: &webkit6::WebView,
    ) -> Option<Rc<Self>> {
        let app = app?;
        let action = gio::SimpleAction::new_stateful(
            "choose",
            Some(glib::VariantTy::STRING),
            &String::new().to_variant(),
        );
        let control = Rc::new(Self {
            app: Arc::clone(app),
            kind,
            accounts: accounts.iter().map(|(id, _)| id.clone()).collect(),
            from: from.clone(),
            editor: editor.clone(),
            library: RefCell::new(library(app)),
            read: Cell::new(None),
            choice: RefCell::new(None),
            action,
            button: gtk::MenuButton::new(),
            ready: Cell::new(false),
        });
        control.build_button();
        control.connect_sender_changes();
        Some(control)
    }

    pub(super) fn widget(&self) -> &gtk::MenuButton {
        &self.button
    }

    /// The seed for the page-finished batch, and the moment the control starts accepting swaps.
    ///
    /// It rides that batch for the same reason every other open-time hook does: sent any earlier
    /// it lands on an undefined `window.setComposerSignature`, and the composer opens with no
    /// signature at all, with nothing logged.
    pub(super) fn seed_script(&self) -> String {
        self.ready.set(true);
        let body = self.current();
        self.mark(body.as_ref());
        format!(
            "window.setComposerSignature({});",
            signature_seed(body.as_ref())
        )
    }

    /// What a moved composer opens with in place of [`Self::seed_script`]: the choice the composer
    /// it left had made, with nothing seeded, because its document already carries the signature.
    pub(super) fn carry_on(&self, moved: &MovedSignature) {
        self.choice.replace(match moved {
            MovedSignature::NoSignature => Some(SignatureChoice::NoSignature),
            MovedSignature::Chosen { id } => Some(SignatureChoice::Named(id.clone())),
            MovedSignature::Untouched | MovedSignature::FollowsAccount => None,
        });
        self.ready.set(true);
        self.mark(self.current().as_ref());
    }

    /// What this composer is doing with the signature, for a composer moved from it to carry on.
    pub(super) fn moved(&self) -> MovedSignature {
        match &*self.choice.borrow() {
            None => MovedSignature::FollowsAccount,
            Some(SignatureChoice::NoSignature) => MovedSignature::NoSignature,
            Some(SignatureChoice::Named(id)) => MovedSignature::Chosen { id: id.clone() },
        }
    }

    /// Pushes the resolved signature into the editor and re-marks the menu.
    ///
    /// Safe to call at any time: the seam replaces only **this message's** signature region; the
    /// one that is a direct child of the editor, never a quoted original's; so the user's typed
    /// text, their trimming of the quote and the caret all stay where they are.
    fn apply(&self) {
        if !self.ready.get() {
            return;
        }
        let body = self.current();
        let script = format!(
            "window.setComposerSignature({});",
            signature_seed(body.as_ref())
        );
        self.editor
            .evaluate_javascript(&script, None, None, None::<&gio::Cancellable>, |_| {});
        self.mark(body.as_ref());
    }

    /// The signature this message should carry right now, per the shared precedence rule.
    fn current(&self) -> Option<SignatureBody> {
        let account = self.selected_account();
        resolve(
            self.choice.borrow().as_ref(),
            account.as_deref(),
            self.kind,
            |account, slot| self.app.resolve_signature(account.to_owned(), slot),
            |id| self.app.signature_body(id.to_owned()),
        )
    }

    fn selected_account(&self) -> Option<String> {
        usize::try_from(self.from.selected())
            .ok()
            .and_then(|index| self.accounts.get(index))
            .cloned()
    }

    /// Checks whatever is in force in the menu. Setting the state does not activate the action,
    /// so re-marking cannot re-enter the handler below.
    fn mark(&self, body: Option<&SignatureBody>) {
        let current = body.map_or("", |body| body.id.as_str());
        self.action.set_state(&current.to_variant());
        self.list();
    }

    /// Lists the library again when `read` is a read of it the control has not followed yet.
    pub(super) fn follow(&self, read: u64) {
        if self
            .read
            .replace(Some(read))
            .is_none_or(|followed| followed == read)
        {
            return;
        }
        let library = library(&self.app);
        if *self.library.borrow() != library {
            self.library.replace(library);
            self.list();
        }
    }

    fn list(&self) {
        let library = self.library.borrow();
        let current = self
            .action
            .state()
            .and_then(|state| state.str().map(str::to_owned))
            .unwrap_or_default();
        choice_menu::set(
            &self.button,
            &[ChoiceSection {
                heading: None,
                choices: signature_menu(&library, &current),
            }],
        );
        self.button.set_visible(!library.is_empty());
    }

    fn build_button(self: &Rc<Self>) {
        let group = gio::SimpleActionGroup::new();
        group.add_action(&self.action);
        self.button.set_label(l10n::compose_signature_label());
        self.list();
        self.button.insert_action_group("signature", Some(&group));

        let control = Rc::downgrade(self);
        self.action.connect_activate(move |_, target| {
            let Some(control) = control.upgrade() else {
                return;
            };
            // Picking from the menu is an explicit choice, **including** "None": which is why it
            // becomes `NoSignature` rather than clearing the choice. Clearing it would mean
            // "follow the account", and the next From change would put a signature back on a
            // message the user had just taken it off.
            let chosen = target.and_then(glib::Variant::str).unwrap_or_default();
            let choice = if chosen.is_empty() {
                SignatureChoice::NoSignature
            } else {
                SignatureChoice::Named(chosen.to_owned())
            };
            control.choice.replace(Some(choice));
            control.apply();
        });
    }

    /// Re-resolves when the From account changes, so a work signature never goes out under a
    /// personal address; the failure the setting exists to prevent, which is why it is automatic
    /// rather than a reminder. An explicit per-message choice resolves to itself and so survives
    /// untouched.
    fn connect_sender_changes(self: &Rc<Self>) {
        // Weak, so the control (which holds the picker) and the picker's handler do not keep each
        // other alive past the draft they belong to.
        let control = Rc::downgrade(self);
        self.from.connect_selected_notify(move |_| {
            if let Some(control) = control.upgrade() {
                control.apply();
            }
        });
    }
}

/// The library's ids and names, in the user's order.
fn library(app: &MailcalApp) -> Vec<(String, String)> {
    app.signatures_page()
        .signatures
        .into_iter()
        .map(|entry| (entry.id, entry.name))
        .collect()
}

/// The picker's menu: **None**, then the library, the signature in force (`current`, `""` for
/// none) checked.
///
/// Every entry runs the one action with the id it selects, so "None" is a choice the user makes
/// rather than the absence of one. The id rides as the target value rather than in a detailed
/// action string: it is opaque CSPRNG output, and `"signature.choose::<id>"` would have to
/// survive that parser.
fn signature_menu(library: &[(String, String)], current: &str) -> Vec<Choice> {
    std::iter::once(("", l10n::settings_signatures_none()))
        .chain(
            library
                .iter()
                .map(|(id, name)| (id.as_str(), name.as_str())),
        )
        .map(|(id, name)| Choice {
            word: name.to_owned(),
            action: "signature.choose".to_owned(),
            target: id.to_variant(),
            chosen: id == current,
        })
        .collect()
}

#[cfg(test)]
#[path = "composer_signature_tests.rs"]
mod tests;
