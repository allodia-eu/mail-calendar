//! The assistant's left column: the people in their groups, each with an avatar, a name, what is
//! known of their time and a way to take them off, and an add field under each heading. It lines up
//! with the timeline band for band ([`super::layout::arrange`]).
//!
//! The headings and their add fields are built once, so typing into one survives a new snapshot;
//! only the rows under them are drawn again.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use adw::prelude::*;
use gtk::{accessible::Property as AccessibleProperty, glib};
use mailcal_bindings::{
    MailcalApp, SchedulingGroup, SchedulingRoom, SchedulingRooms, SchedulingRow, SchedulingRowState,
};

use super::{
    layout::{HEADER, HEADING_HEIGHT, ROW_HEIGHT},
    roster::{group_title, rooms_note, shown_name, subtitle},
};
use crate::{
    l10n,
    ui::{avatar, controls, icons, recipients::RecipientField},
};

/// Adds an address under a group.
pub(super) type Add = Rc<dyn Fn(SchedulingGroup, &str, Option<String>) -> bool>;

/// What the column asks of the assistant.
#[derive(Clone)]
pub(super) struct Actions {
    /// Adds an address typed under a group, with its name when the room list gave one; `false`
    /// when it was refused.
    pub(super) add: Add,
    pub(super) remove: Rc<dyn Fn(&str)>,
    /// The room list is wanted.
    pub(super) list_rooms: Rc<dyn Fn()>,
}

/// The column.
pub(super) struct People {
    root: gtk::Box,
    groups: Vec<GroupWidgets>,
    rooms: Rc<RoomsMenu>,
    remove: Rc<dyn Fn(&str)>,
}

struct GroupWidgets {
    group: SchedulingGroup,
    container: gtk::Box,
    rows: gtk::Box,
}

impl People {
    pub(super) fn new(app: Option<&Arc<MailcalApp>>, actions: &Actions) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_size_request(300, -1);
        root.set_hexpand_set(true);
        root.set_hexpand(false);
        let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        spacer.set_size_request(-1, px(HEADER));
        root.append(&spacer);
        let rooms = RoomsMenu::new(actions);
        let groups = [
            SchedulingGroup::Organiser,
            SchedulingGroup::Required,
            SchedulingGroup::Optional,
            SchedulingGroup::Rooms,
        ]
        .into_iter()
        .map(|group| {
            let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let heading = heading(group, app.cloned(), actions, &rooms);
            container.append(&heading);
            let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
            container.append(&rows);
            root.append(&container);
            GroupWidgets {
                group,
                container,
                rows,
            }
        })
        .collect();
        Self {
            root,
            groups,
            rooms,
            remove: Rc::clone(&actions.remove),
        }
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Draws the rows again. The organiser's heading shows only with an organiser row.
    pub(super) fn show(&self, rows: &[&SchedulingRow]) {
        for group in &self.groups {
            while let Some(child) = group.rows.first_child() {
                group.rows.remove(&child);
            }
            let mine: Vec<&&SchedulingRow> =
                rows.iter().filter(|row| row.group == group.group).collect();
            for row in &mine {
                group.rows.append(&row_widget(row, &self.remove));
            }
            group
                .container
                .set_visible(group.group != SchedulingGroup::Organiser || !mine.is_empty());
        }
    }

    pub(super) fn show_rooms(&self, rooms: &SchedulingRooms) {
        self.rooms.show(rooms);
    }
}

fn px(value: f64) -> i32 {
    #[allow(clippy::cast_possible_truncation)]
    let whole = value.round() as i32;
    whole
}

fn heading(
    group: SchedulingGroup,
    app: Option<Arc<MailcalApp>>,
    actions: &Actions,
    rooms: &RoomsMenu,
) -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.set_size_request(-1, px(HEADING_HEIGHT));
    line.set_margin_start(12);
    line.set_margin_end(8);
    let title = gtk::Label::new(Some(group_title(group)));
    title.add_css_class("heading");
    title.set_xalign(0.0);
    title.set_valign(gtk::Align::Center);
    title.set_width_chars(8);
    line.append(&title);
    match group {
        SchedulingGroup::Organiser => {}
        SchedulingGroup::Rooms => {
            title.set_hexpand(true);
            line.append(rooms.button());
        }
        SchedulingGroup::Required | SchedulingGroup::Optional => {
            let field = Rc::new(RecipientField::new(l10n::event_invitee_field(), app));
            field.set_placeholder(l10n::event_invitee_field());
            field.set_id(match group {
                SchedulingGroup::Optional => "scheduling-add-optional",
                _ => "scheduling-add-required",
            });
            field.widget().set_hexpand(true);
            field.widget().set_valign(gtk::Align::Center);
            line.append(field.widget());
            connect_field(&field, group, actions);
        }
    }
    line
}

/// An address finished in the field moves straight into the list, as in the form. Deferred: it is
/// the field's own change that says so.
fn connect_field(field: &Rc<RecipientField>, group: SchedulingGroup, actions: &Actions) {
    let add = Rc::clone(&actions.add);
    let taken = Rc::clone(field);
    let take = Rc::new(move || {
        for address in taken.take_finished() {
            add(group, &address, None);
        }
    });
    let on_change = Rc::clone(&take);
    field.connect_changed(move |_| {
        let on_change = Rc::clone(&on_change);
        glib::idle_add_local_once(move || on_change());
    });
    let add = Rc::clone(&actions.add);
    let typed = Rc::clone(field);
    field.connect_activate(move || {
        let text = typed.typed();
        if !text.is_empty() && add(group, &text, None) {
            typed.clear();
        }
    });
}

fn row_widget(row: &SchedulingRow, remove: &Rc<dyn Fn(&str)>) -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    line.set_size_request(-1, px(ROW_HEIGHT));
    line.set_margin_start(12);
    line.set_margin_end(8);
    let face = avatar::view(&avatar::AvatarData::from(&row.avatar), 28);
    face.set_valign(gtk::Align::Center);
    line.append(&face);

    let texts = gtk::Box::new(gtk::Orientation::Vertical, 0);
    texts.set_hexpand(true);
    texts.set_valign(gtk::Align::Center);
    let name = gtk::Label::new(Some(shown_name(row)));
    name.set_xalign(0.0);
    name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    name.set_use_markup(false);
    texts.append(&name);
    let said = subtitle(row);
    if let Some(said) = &said {
        let note = gtk::Label::new(Some(said));
        note.set_xalign(0.0);
        note.add_css_class("caption");
        note.add_css_class("dim-label");
        note.set_ellipsize(gtk::pango::EllipsizeMode::End);
        note.set_use_markup(false);
        texts.append(&note);
    }
    line.append(&texts);

    if let SchedulingRowState::Loading { control } = &row.state
        && let Some(spinner) = controls::spinner(*control)
    {
        line.append(&spinner);
    }
    if row.group != SchedulingGroup::Organiser {
        let spoken = l10n::event_invitee_remove(shown_name(row));
        let button = gtk::Button::from_icon_name(icons::CLOSE);
        button.add_css_class("flat");
        button.set_valign(gtk::Align::Center);
        button.set_tooltip_text(Some(&spoken));
        button.update_property(&[AccessibleProperty::Label(&spoken)]);
        let address = row.address.clone();
        let remove = Rc::clone(remove);
        button.connect_clicked(move |_| {
            // Deferred: taking the person off redraws the row this button sits in.
            let (address, remove) = (address.clone(), Rc::clone(&remove));
            glib::idle_add_local_once(move || remove(&address));
        });
        line.append(&button);
    }
    line
}

/// The Rooms heading's button and what it opens: the listing with how complete it is, and a field
/// for an address, which a server that lists no rooms still takes.
struct RoomsMenu {
    button: gtk::MenuButton,
    note: gtk::Label,
    list: gtk::Box,
    scroll: gtk::ScrolledWindow,
    error: gtk::Label,
    actions: Actions,
    shown: RefCell<Vec<SchedulingRoom>>,
}

impl RoomsMenu {
    fn new(actions: &Actions) -> Rc<Self> {
        let button = gtk::MenuButton::new();
        button.set_icon_name(icons::ADD);
        button.add_css_class("flat");
        button.set_valign(gtk::Align::Center);
        button.set_tooltip_text(Some(l10n::scheduling_rooms_title()));
        button.update_property(&[AccessibleProperty::Label(l10n::scheduling_rooms_title())]);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        content.set_margin_top(10);
        content.set_margin_bottom(10);
        content.set_margin_start(10);
        content.set_margin_end(10);
        content.set_size_request(300, -1);
        let note = gtk::Label::new(None);
        note.set_wrap(true);
        note.set_xalign(0.0);
        note.set_max_width_chars(36);
        note.add_css_class("dim-label");
        content.append(&note);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_child(Some(&list));
        scroll.set_propagate_natural_height(true);
        scroll.set_max_content_height(220);
        content.append(&scroll);
        let scroll = scroll.clone();
        let error = gtk::Label::new(None);
        error.add_css_class("error");
        error.set_xalign(0.0);
        error.set_wrap(true);
        error.set_visible(false);
        content.append(&error);
        let typed = gtk::Entry::new();
        typed.set_placeholder_text(Some(l10n::event_invitee_field()));
        typed.set_widget_name("scheduling-add-room");
        typed.update_property(&[AccessibleProperty::Label(l10n::scheduling_rooms_title())]);
        content.append(&typed);
        let popover = gtk::Popover::new();
        popover.set_child(Some(&content));
        button.set_popover(Some(&popover));

        let menu = Rc::new(Self {
            button,
            note,
            list,
            scroll,
            error,
            actions: actions.clone(),
            shown: RefCell::new(Vec::new()),
        });
        let asking = Rc::clone(&menu.actions.list_rooms);
        popover.connect_show(move |_| asking());
        let owner = Rc::downgrade(&menu);
        let entry = typed.clone();
        typed.connect_activate(move |_| {
            let Some(menu) = owner.upgrade() else {
                return;
            };
            let text = entry.text().to_string();
            if text.trim().is_empty() {
                return;
            }
            if (menu.actions.add)(SchedulingGroup::Rooms, text.trim(), None) {
                entry.set_text("");
                menu.error.set_visible(false);
            } else {
                menu.error.set_text(l10n::event_invitee_not_an_address());
                menu.error.set_visible(true);
            }
        });
        menu
    }

    fn button(&self) -> &gtk::MenuButton {
        &self.button
    }

    fn show(self: &Rc<Self>, rooms: &SchedulingRooms) {
        let note = rooms_note(rooms.state, rooms.coverage);
        self.note.set_text(note.unwrap_or_default());
        self.note.set_visible(note.is_some());
        if *self.shown.borrow() == rooms.rooms {
            return;
        }
        self.scroll.set_visible(!rooms.rooms.is_empty());
        self.shown.replace(rooms.rooms.clone());
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        for room in &rooms.rooms {
            self.list.append(&self.room_button(room));
        }
    }

    fn room_button(self: &Rc<Self>, room: &SchedulingRoom) -> gtk::Button {
        let name = room.name.clone().unwrap_or_else(|| room.address.clone());
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let label = gtk::Label::new(Some(&name));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        label.set_use_markup(false);
        line.append(&label);
        if let Some(seats) = room.capacity {
            let capacity = gtk::Label::new(Some(&l10n::scheduling_room_capacity(i64::from(seats))));
            capacity.add_css_class("dim-label");
            capacity.add_css_class("caption");
            line.append(&capacity);
        }
        let button = gtk::Button::new();
        button.add_css_class("flat");
        button.set_child(Some(&line));
        button.update_property(&[AccessibleProperty::Label(&name)]);
        let owner = Rc::downgrade(self);
        let (address, named) = (room.address.clone(), room.name.clone());
        button.connect_clicked(move |_| {
            let Some(menu) = owner.upgrade() else {
                return;
            };
            if (menu.actions.add)(SchedulingGroup::Rooms, &address, named.clone()) {
                menu.error.set_visible(false);
                if let Some(popover) = menu.button.popover() {
                    popover.popdown();
                }
            } else {
                menu.error.set_text(l10n::event_invitee_already_invited());
                menu.error.set_visible(true);
            }
        });
        button
    }
}
