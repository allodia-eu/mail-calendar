//! Linux calendar state and GTK rendering.

mod anchor;
mod answer;
pub(super) mod attendees;
mod blocks;
mod cldr;
mod conference;
pub(in crate::ui) mod date;
mod detail;
mod dialogs;
mod dialogs_series;
mod draft_fields;
mod drag;
mod editor;
pub(super) mod event_actions;
mod event_notes;
mod event_window;
mod flyout;
mod grid;
pub(super) mod invitees_editor;
mod loading;
mod meeting;
pub(super) mod meeting_row;
mod model;
pub(in crate::ui) mod paint;
mod pane;
mod peek;
mod reference;
mod repeat;
mod repeat_editor;
mod scheduling;
mod side_pane;
mod side_pane_list;
mod side_pane_menu;
mod side_pane_month;
mod time_list;
mod views;
mod when;

pub(crate) use drag::CreateSlot;
pub(crate) use editor::meeting_words;
#[cfg(test)]
pub(crate) use grid::{labels_widget_tests, open_drawn_widget_tests, widget_tests};
pub(crate) use model::{CalendarMode, CalendarModel, EventIdentity};
pub(crate) use pane::CalendarPane;
pub(super) use scheduling::pull as scheduling_pulled;
#[cfg(test)]
pub(crate) use scheduling::widget_tests as scheduling_tests;
pub(crate) use side_pane::{CalendarSide, PaneInput};

#[cfg(test)]
#[path = "calendar/detail_widget_tests.rs"]
pub(crate) mod detail_tests;
#[cfg(test)]
#[path = "calendar/dialogs_series_widget_tests.rs"]
pub(crate) mod dialog_tests;
#[cfg(test)]
#[path = "calendar/side_pane_widget_tests.rs"]
pub(crate) mod side_pane_widget_tests;
#[cfg(test)]
#[path = "calendar/views_widget_tests.rs"]
pub(crate) mod views_tests;
