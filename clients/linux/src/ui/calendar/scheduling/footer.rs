//! Under the timeline: whether everyone is free, the times that suit, and the legend.

use std::rc::Rc;

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::{SchedulingBlockKind, SchedulingSnapshot, SchedulingSuggestion};

use super::paint;
use crate::{
    l10n,
    ui::{
        calendar::{
            date::{clock, medium_date, parse_wall},
            paint::Rect,
        },
        icons,
    },
};

/// What the summary line says. Only a settled answer says everyone is free: an unknown one says
/// not everyone could be checked.
pub(super) fn summary_text(everyone_free: Option<bool>) -> &'static str {
    match everyone_free {
        Some(true) => l10n::scheduling_everyone_free(),
        Some(false) => l10n::scheduling_someone_busy(),
        None => l10n::scheduling_not_everyone_checked(),
    }
}

fn summary_icon(everyone_free: Option<bool>) -> &'static str {
    match everyone_free {
        Some(true) => icons::GAP_FILLED,
        Some(false) => icons::WARNING,
        None => icons::NOTICE_INFORMATIONAL,
    }
}

/// A suggestion as a button reads it: its day and time, and what is not settled about it.
pub(super) fn suggestion_text(
    suggestion: &SchedulingSuggestion,
    use_24_hour: bool,
) -> (String, Option<String>) {
    let day = parse_wall(&suggestion.start)
        .map_or_else(String::new, |at| format!("{}, ", medium_date(at.date())));
    let when = format!(
        "{day}{}–{}",
        clock(suggestion.start_minutes, use_24_hour),
        clock(suggestion.end_minutes % 1440, use_24_hour)
    );
    let mut notes = Vec::new();
    if suggestion.optional_busy > 0 {
        notes.push(l10n::scheduling_suggestion_optional_busy(i64::from(
            suggestion.optional_busy,
        )));
    }
    if suggestion.not_checked > 0 {
        notes.push(l10n::scheduling_suggestion_not_checked(i64::from(
            suggestion.not_checked,
        )));
    }
    (when, (!notes.is_empty()).then(|| notes.join(", ")))
}

type Name = fn() -> &'static str;

pub(super) const LEGEND: [(SchedulingBlockKind, Name); 7] = [
    (SchedulingBlockKind::Busy, l10n::scheduling_block_busy),
    (
        SchedulingBlockKind::Tentative,
        l10n::scheduling_block_tentative,
    ),
    (
        SchedulingBlockKind::OutOfOffice,
        l10n::scheduling_block_out_of_office,
    ),
    (
        SchedulingBlockKind::WorkingElsewhere,
        l10n::scheduling_block_working_elsewhere,
    ),
    (
        SchedulingBlockKind::NoInformation,
        l10n::scheduling_block_no_information,
    ),
    (
        SchedulingBlockKind::ThisMeeting,
        l10n::scheduling_block_this_meeting,
    ),
    (
        SchedulingBlockKind::Unavailable,
        l10n::scheduling_block_unavailable,
    ),
];

pub(super) struct Footer {
    root: gtk::Box,
    icon: gtk::Image,
    summary: gtk::Label,
    suggestions: gtk::Box,
    pick: Rc<dyn Fn(&SchedulingSuggestion)>,
}

impl Footer {
    pub(super) fn new(pick: Rc<dyn Fn(&SchedulingSuggestion)>) -> Rc<Self> {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.set_margin_start(12);
        root.set_margin_end(12);
        root.set_margin_top(10);
        root.set_margin_bottom(10);

        let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let icon = gtk::Image::new();
        let summary = gtk::Label::new(None);
        summary.add_css_class("heading");
        summary.set_xalign(0.0);
        line.append(&icon);
        line.append(&summary);
        root.append(&line);

        let title = gtk::Label::new(Some(l10n::scheduling_suggestions_title()));
        title.add_css_class("caption-heading");
        title.set_xalign(0.0);
        root.append(&title);
        let suggestions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
        scroll.set_child(Some(&suggestions));
        scroll.set_propagate_natural_height(true);
        root.append(&scroll);
        root.append(&legend());
        Rc::new(Self {
            root,
            icon,
            summary,
            suggestions,
            pick,
        })
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    pub(super) fn show(self: &Rc<Self>, snapshot: &SchedulingSnapshot, use_24_hour: bool) {
        self.icon
            .set_icon_name(Some(summary_icon(snapshot.everyone_free)));
        self.summary.set_text(summary_text(snapshot.everyone_free));
        while let Some(child) = self.suggestions.first_child() {
            self.suggestions.remove(&child);
        }
        if snapshot.suggestions.is_empty() {
            let none = gtk::Label::new(Some(l10n::scheduling_suggestions_none()));
            none.add_css_class("dim-label");
            none.set_xalign(0.0);
            self.suggestions.append(&none);
            return;
        }
        for suggestion in &snapshot.suggestions {
            self.suggestions
                .append(&self.suggestion_button(suggestion, use_24_hour));
        }
    }

    fn suggestion_button(
        self: &Rc<Self>,
        suggestion: &SchedulingSuggestion,
        use_24_hour: bool,
    ) -> gtk::Button {
        let (when, note) = suggestion_text(suggestion, use_24_hour);
        let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let time = gtk::Label::new(Some(&when));
        time.set_use_markup(false);
        text.append(&time);
        let mut spoken = when;
        if let Some(note) = note {
            let detail = gtk::Label::new(Some(&note));
            detail.add_css_class("caption");
            detail.add_css_class("dim-label");
            text.append(&detail);
            spoken = format!("{spoken}, {note}");
        }
        let button = gtk::Button::new();
        button.set_child(Some(&text));
        button.update_property(&[AccessibleProperty::Label(&spoken)]);
        let owner = Rc::downgrade(self);
        let chosen = suggestion.clone();
        button.connect_clicked(move |_| {
            if let Some(footer) = owner.upgrade() {
                (footer.pick)(&chosen);
            }
        });
        button
    }
}

fn legend() -> gtk::FlowBox {
    let flow = gtk::FlowBox::new();
    flow.set_selection_mode(gtk::SelectionMode::None);
    flow.set_max_children_per_line(7);
    flow.set_column_spacing(14);
    flow.set_row_spacing(4);
    flow.set_homogeneous(false);
    for (kind, name) in LEGEND {
        let entry = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let swatch = gtk::DrawingArea::builder()
            .content_width(24)
            .content_height(14)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .valign(gtk::Align::Center)
            .build();
        swatch.set_draw_func(move |_, context, width, height| {
            paint::paint_kind(
                context,
                Rect {
                    x: 0.0,
                    y: 0.0,
                    width: f64::from(width),
                    height: f64::from(height),
                },
                kind,
                adw::StyleManager::default().is_dark(),
            );
        });
        let weak = swatch.downgrade();
        let manager = adw::StyleManager::default();
        let handler = manager.connect_dark_notify(move |_| {
            if let Some(swatch) = weak.upgrade() {
                swatch.queue_draw();
            }
        });
        let handler = std::cell::RefCell::new(Some(handler));
        swatch.connect_destroy(move |_| {
            if let Some(handler) = handler.take() {
                manager.disconnect(handler);
            }
        });
        entry.append(&swatch);
        let label = gtk::Label::new(Some(name()));
        label.add_css_class("caption");
        entry.append(&label);
        flow.insert(&entry, -1);
    }
    flow
}
