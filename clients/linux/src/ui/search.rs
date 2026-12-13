//! Linux mail-search state and GTK chrome.

pub(crate) mod bar;
mod form;
mod model;
mod recent;
mod scope;

pub(crate) use bar::SearchBar;
pub(crate) use model::{QueryChange, SearchState};
