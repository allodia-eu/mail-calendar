//! The refresh controls (`docs/sync-progress.md`, "A refresh someone asked for shows that it is
//! working"): a button that turns into a spinner while the core says its refresh runs, and is held
//! meanwhile so it cannot be pressed again.

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::ControlState;

use crate::l10n;

const IDLE: &str = "idle";
const RUNNING: &str = "running";

/// What a refresh control looks like in `control`'s state.
pub(crate) struct RefreshLook {
    /// The control's spinner shows in place of its glyph or label.
    pub(crate) spinner: bool,
    /// The control can be pressed.
    pub(crate) enabled: bool,
}

impl RefreshLook {
    pub(crate) fn of(control: ControlState) -> Self {
        Self {
            spinner: control.running,
            enabled: control.enabled,
        }
    }
}

/// A button whose idle face is `idle`, replaced by a spinner of the same size while its refresh
/// runs. Its accessible name says so meanwhile.
pub(crate) struct RefreshButton {
    button: gtk::Button,
    faces: gtk::Stack,
    name: &'static str,
}

impl RefreshButton {
    /// A button drawn as `idle`, named `name` to assistive technology and as a tooltip.
    pub(crate) fn new(idle: &impl IsA<gtk::Widget>, name: &'static str) -> Self {
        let faces = gtk::Stack::new();
        faces.add_named(idle, Some(IDLE));
        let spinner = adw::Spinner::new();
        spinner.set_halign(gtk::Align::Center);
        spinner.set_valign(gtk::Align::Center);
        faces.add_named(&spinner, Some(RUNNING));
        let button = gtk::Button::new();
        button.set_child(Some(&faces));
        let this = Self {
            button,
            faces,
            name,
        };
        this.show(ControlState {
            enabled: true,
            running: false,
        });
        this
    }

    pub(crate) fn button(&self) -> &gtk::Button {
        &self.button
    }

    /// Draws the core's state: the spinner and a name saying it runs, and held, while it does.
    pub(crate) fn show(&self, control: ControlState) {
        let look = RefreshLook::of(control);
        self.faces
            .set_visible_child_name(if look.spinner { RUNNING } else { IDLE });
        self.button.set_sensitive(look.enabled);
        let name = if look.spinner {
            l10n::action_refreshing()
        } else {
            self.name
        };
        self.button.set_tooltip_text(Some(name));
        self.button
            .update_property(&[AccessibleProperty::Label(name)]);
    }
}
