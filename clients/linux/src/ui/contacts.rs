//! Linux contacts state and GTK rendering.

mod books;
mod detail;
mod dialog;
mod editor;
mod model;
pub(crate) mod pane;
mod side_pane;

pub(crate) use books::BookInput;
pub(crate) use editor::EditTarget;
/// Named only by the showcase hook, which a release build without `dev-harness` compiles out.
#[cfg(any(debug_assertions, feature = "dev-harness"))]
pub(crate) use model::PersonRow;
pub(crate) use model::{CardChoice, CardPurpose, ContactsModel};
pub(crate) use pane::ContactsPane;
