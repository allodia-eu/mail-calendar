//! libadwaita calendar shell: mode menu, navigation cluster, and surface stack.

use std::{collections::HashMap, sync::Arc};

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::{CalendarWriteStatus, ControlState, MailcalApp};

use super::{
    super::AppInput,
    detail::DetailView,
    dialogs,
    grid::GridSurface,
    loading::LoadingPill,
    model::{CalendarDialog, CalendarMode, CalendarModel},
    side_pane::{CalendarSide, SidePane},
    views::{self, AgendaDrawn, MonthDrawn},
};
use crate::{
    l10n,
    ui::{icons, notice_rules::AccountMark},
};

pub(crate) struct CalendarPane {
    root: adw::ToolbarView,
    title: adw::WindowTitle,
    mode: gtk::MenuButton,
    previous: gtk::Button,
    next: gtk::Button,
    new_event: gtk::Button,
    /// The pane beside the grid, which the shell places in the folder pane's column.
    side: SidePane,
    status: gtk::Box,
    status_spinner: gtk::Spinner,
    status_label: gtk::Label,
    status_retry: gtk::Button,
    refresh_spinner: adw::Spinner,
    surfaces: gtk::Stack,
    grid: GridSurface,
    month: gtk::Grid,
    /// Shown over the month while it is not materialized.
    month_loading: LoadingPill,
    month_drawn: Option<MonthDrawn>,
    agenda: gtk::ListBox,
    agenda_drawn: Option<AgendaDrawn>,
    parent: adw::ApplicationWindow,
    sender: relm4::Sender<AppInput>,
    shown_dialog_generation: u64,
    /// The detail window last presented, kept current by `render` while the model holds it.
    detail: Option<DetailView>,
}

impl CalendarPane {
    pub(crate) fn new(parent: &adw::ApplicationWindow, sender: relm4::Sender<AppInput>) -> Self {
        let root = adw::ToolbarView::new();
        let header = adw::HeaderBar::new();
        header.set_show_start_title_buttons(false);
        header.set_show_end_title_buttons(true);
        let title = adw::WindowTitle::new(l10n::nav_calendar(), "");
        header.set_title_widget(Some(&title));

        let mode = mode_menu(&sender);
        header.pack_start(&mode);
        let navigation = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        navigation.add_css_class("linked");
        let previous = icon_button(icons::PREVIOUS, l10n::calendar_prev_week());
        let today = gtk::Button::with_label(l10n::calendar_today());
        today.update_property(&[AccessibleProperty::Label(l10n::calendar_back_to_today())]);
        let next = icon_button(icons::NEXT, l10n::calendar_next_week());
        let input = sender.clone();
        previous.connect_clicked(move |_| input.emit(AppInput::StepCalendar(-1)));
        let input = sender.clone();
        today.connect_clicked(move |_| input.emit(AppInput::CalendarToday));
        let input = sender.clone();
        next.connect_clicked(move |_| input.emit(AppInput::StepCalendar(1)));
        navigation.append(&previous);
        navigation.append(&today);
        navigation.append(&next);
        header.pack_start(&navigation);

        let status = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        status.set_valign(gtk::Align::Center);
        let status_spinner = gtk::Spinner::new();
        let status_label = gtk::Label::new(None);
        let status_retry = gtk::Button::with_label(l10n::action_refresh());
        status_retry.add_css_class("flat");
        let input = sender.clone();
        status_retry.connect_clicked(move |_| input.emit(AppInput::RefreshCalendar));
        status.append(&status_spinner);
        status.append(&status_label);
        status.append(&status_retry);
        header.pack_end(&status);
        // The refresh the core says is running, whichever way it was asked for: the write badge
        // above clears as a refresh starts, so it cannot carry this.
        let refresh_spinner = adw::Spinner::new();
        refresh_spinner.set_valign(gtk::Align::Center);
        refresh_spinner.set_tooltip_text(Some(l10n::action_refreshing()));
        refresh_spinner.set_visible(false);
        header.pack_end(&refresh_spinner);
        let new_event = gtk::Button::with_label(l10n::action_new_event());
        new_event.add_css_class("suggested-action");
        new_event.update_property(&[AccessibleProperty::Label(l10n::action_new_event())]);
        let input = sender.clone();
        new_event.connect_clicked(move |button| {
            // The flyout opens under the button.
            super::anchor::set_widget(button);
            input.emit(AppInput::BeginNewEvent);
        });
        header.pack_end(&new_event);
        root.add_top_bar(&header);

        let grid = GridSurface::new(sender.clone());
        let month = gtk::Grid::new();
        month.set_column_homogeneous(true);
        month.set_row_homogeneous(true);
        month.update_property(&[AccessibleProperty::Label(l10n::calendar_view_month())]);
        let month_scroll = gtk::ScrolledWindow::new();
        month_scroll.set_child(Some(&month));
        let agenda = gtk::ListBox::new();
        agenda.add_css_class("boxed-list");
        agenda.set_selection_mode(gtk::SelectionMode::None);
        agenda.update_property(&[AccessibleProperty::Label(l10n::calendar_view_agenda())]);
        let agenda_scroll = gtk::ScrolledWindow::new();
        agenda_scroll.set_child(Some(&agenda));
        // Today always moves something (docs/calendar.md §3): beside moving the focus, it brings
        // the current hour back into a time grid and the agenda back to its start, today.
        let frame_now = grid.frame_now();
        let agenda_top = agenda_scroll.vadjustment();
        today.connect_clicked(move |_| {
            frame_now();
            agenda_top.set_value(agenda_top.lower());
        });
        let surfaces = gtk::Stack::new();
        surfaces.set_transition_type(gtk::StackTransitionType::Crossfade);
        surfaces.add_named(&grid.root, Some("grid"));
        let (month_body, month_loading) = LoadingPill::over(&month_scroll, true);
        surfaces.add_named(&month_body, Some("month"));
        surfaces.add_named(&agenda_scroll, Some("agenda"));
        root.set_content(Some(&surfaces));

        Self {
            root,
            title,
            mode,
            previous,
            next,
            new_event,
            side: SidePane::new(&sender),
            status,
            status_spinner,
            status_label,
            status_retry,
            refresh_spinner,
            surfaces,
            grid,
            month,
            month_loading,
            month_drawn: None,
            agenda,
            agenda_drawn: None,
            parent: parent.clone(),
            sender,
            shown_dialog_generation: 0,
            detail: None,
        }
    }

    pub(crate) fn widget(&self) -> &adw::ToolbarView {
        &self.root
    }

    pub(crate) fn opened(&self) {
        self.grid.opened();
    }

    /// The calendar pane, for the folder pane's column.
    pub(crate) fn side(&self) -> &gtk::Box {
        self.side.widget()
    }

    /// Draws the refresh the core says is running, on the control that asks for one.
    pub(crate) fn show_refresh(&self, control: ControlState) {
        self.refresh_spinner.set_visible(control.running);
    }

    pub(crate) fn render(
        &mut self,
        model: &CalendarModel,
        side: &CalendarSide,
        marks: &HashMap<String, AccountMark>,
        app: Option<&Arc<MailcalApp>>,
    ) {
        self.side.render(side, marks);
        self.title.set_title(&model.period_title());
        self.title.set_subtitle(&model.agenda.timezone);
        self.mode.set_label(mode_label(model.mode));
        self.new_event.set_sensitive(model.can_create());
        // The agenda has no period to step through; Today still takes it back to today.
        let navigation_enabled = model.mode != CalendarMode::Agenda;
        self.previous.set_sensitive(navigation_enabled);
        self.next.set_sensitive(navigation_enabled);
        self.previous
            .set_tooltip_text(Some(&previous_label(model.mode)));
        self.next.set_tooltip_text(Some(&next_label(model.mode)));
        render_status(self, model.write_status);
        match model.mode {
            CalendarMode::Month => {
                views::render_month(&self.month, model, &self.sender, &mut self.month_drawn);
                self.month_loading.show(!model.month.is_materialized);
                self.surfaces.set_visible_child_name("month");
            }
            CalendarMode::Agenda => {
                views::render_agenda(&self.agenda, model, &self.sender, &mut self.agenda_drawn);
                self.surfaces.set_visible_child_name("agenda");
            }
            _ => {
                self.grid
                    .render(model, adw::StyleManager::default().is_dark());
                self.surfaces.set_visible_child_name("grid");
            }
        }
        if model.dialog_generation != self.shown_dialog_generation {
            self.shown_dialog_generation = model.dialog_generation;
            self.detail = model.dialog.as_ref().and_then(|dialog| {
                dialogs::present(
                    &self.parent,
                    self.surfaces.upcast_ref(),
                    dialog,
                    self.sender.clone(),
                    app,
                    model.uses_24_hour(),
                )
            });
        }
        match (&model.dialog, &self.detail) {
            (Some(CalendarDialog::Detail(detail)), Some(view)) => {
                view.show(detail, model.write_status == CalendarWriteStatus::Saving);
            }
            (_, Some(_)) => self.detail = None,
            _ => {}
        }
    }
}

/// What the header's write badge says, and whether it offers Refresh: a write that did not
/// settle is refreshed from the server, never sent again.
pub(super) fn status_badge(status: CalendarWriteStatus) -> Option<(&'static str, bool)> {
    match status {
        CalendarWriteStatus::Idle => None,
        CalendarWriteStatus::Saving => Some((l10n::calendar_saving(), false)),
        CalendarWriteStatus::Saved => Some((l10n::calendar_saved(), false)),
        CalendarWriteStatus::NotSaved => Some((l10n::calendar_save_failed(), true)),
        CalendarWriteStatus::Unconfirmed => Some((l10n::calendar_save_unconfirmed(), true)),
    }
}

fn render_status(pane: &CalendarPane, status: CalendarWriteStatus) {
    let saving = status == CalendarWriteStatus::Saving;
    pane.status_spinner.set_visible(saving);
    if saving {
        pane.status_spinner.start();
    } else {
        pane.status_spinner.stop();
    }
    let badge = status_badge(status);
    pane.status.set_visible(badge.is_some());
    pane.status_label.set_visible(badge.is_some());
    pane.status_retry
        .set_visible(badge.is_some_and(|(_, retry)| retry));
    if let Some((label, _)) = badge {
        pane.status_label.set_label(label);
    }
}

fn mode_menu(sender: &relm4::Sender<AppInput>) -> gtk::MenuButton {
    let menu = gtk::MenuButton::new();
    menu.update_property(&[AccessibleProperty::Label(l10n::calendar_view_label())]);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    for index in 0..=5 {
        let mode = CalendarMode::from_index(index);
        let button = gtk::Button::with_label(mode_label(mode));
        button.add_css_class("flat");
        button.update_property(&[AccessibleProperty::Label(mode_label(mode))]);
        let input = sender.clone();
        button.connect_clicked(move |_| input.emit(AppInput::SetCalendarMode(mode)));
        list.append(&button);
    }
    let popover = gtk::Popover::new();
    popover.set_child(Some(&list));
    menu.set_popover(Some(&popover));
    menu
}

fn icon_button(icon: &str, label: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.set_tooltip_text(Some(label));
    button.update_property(&[AccessibleProperty::Label(label)]);
    button
}

fn mode_label(mode: CalendarMode) -> &'static str {
    match mode {
        CalendarMode::Day => l10n::calendar_view_day(),
        CalendarMode::ThreeDay => l10n::calendar_view_three_day(),
        CalendarMode::WorkWeek => l10n::calendar_view_work_week(),
        CalendarMode::Week => l10n::calendar_view_week(),
        CalendarMode::Month => l10n::calendar_view_month(),
        CalendarMode::Agenda => l10n::calendar_view_agenda(),
    }
}

fn previous_label(mode: CalendarMode) -> String {
    match mode {
        CalendarMode::Day => l10n::calendar_prev_day().to_owned(),
        CalendarMode::ThreeDay => l10n::calendar_prev_days(3),
        CalendarMode::Month => l10n::calendar_prev_month().to_owned(),
        _ => l10n::calendar_prev_week().to_owned(),
    }
}

fn next_label(mode: CalendarMode) -> String {
    match mode {
        CalendarMode::Day => l10n::calendar_next_day().to_owned(),
        CalendarMode::ThreeDay => l10n::calendar_next_days(3),
        CalendarMode::Month => l10n::calendar_next_month().to_owned(),
        _ => l10n::calendar_next_week().to_owned(),
    }
}

#[cfg(test)]
#[path = "pane_tests.rs"]
mod tests;
