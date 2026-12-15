//! A label drawn as a chip: the look the core resolves for it (`docs/labels.md`, rule 6), in the
//! swatch for a light or a dark theme, with "+N" for the labels a row had no room for.
//!
//! The colours are the core's. Each distinct look gets one style class, whose rules are loaded the
//! first time it is drawn, so a recycled list row changes a class and builds no style of its own.

use std::{cell::RefCell, collections::HashSet, rc::Rc};

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::{LabelLook, Swatch};

use crate::l10n;

/// What a press on a chip does, told the label as drawn.
pub(crate) type Pressed = Rc<dyn Fn(&LabelLook)>;

const SHAPE_CSS: &str = ".mailcal-label-chip {
  border-radius: 9999px;
  border-style: solid;
  border-width: 1px;
  padding: 0 8px;
  min-height: 0;
  min-width: 0;
  font-size: smaller;
  font-weight: normal;
}
button.mailcal-label-chip { background-image: none; box-shadow: none; }
button.mailcal-label-chip:hover { filter: brightness(0.95); }
.mailcal-label-more { font-size: smaller; opacity: 0.7; }
.mailcal-label-dot {
  border-radius: 9999px;
  border-style: solid;
  border-width: 1px;
  min-width: 18px;
  min-height: 18px;
}
";

/// The style class a pair of swatches is drawn with, so two labels of one colour share it.
pub(crate) fn class_for(light: &Swatch, dark: &Swatch) -> String {
    let part = |swatch: &Swatch| {
        [&swatch.background, &swatch.text, &swatch.border]
            .map(|colour| colour.trim_start_matches('#').to_ascii_lowercase())
            .join("-")
    };
    format!("mailcal-lc-{}-{}", part(light), part(dark))
}

/// The class a label's look is drawn with.
#[cfg(test)]
fn class_of(look: &LabelLook) -> String {
    class_for(&look.light, &look.dark)
}

/// The rules of `class` for the two swatches, the dark one under the theme's dark preference.
pub(crate) fn rules_for(class: &str, light: &Swatch, dark: &Swatch) -> String {
    let rule = |swatch: &Swatch| {
        format!(
            "background-color: {}; color: {}; border-color: {};",
            swatch.background, swatch.text, swatch.border
        )
    };
    format!(
        ".{class} {{ {} }}\n@media (prefers-color-scheme: dark) {{ .{class} {{ {} }} }}\n",
        rule(light),
        rule(dark)
    )
}

thread_local! {
    static LOADED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Loads the shape of every chip once, and the colours of a pair of swatches the first time they
/// are drawn. Answers the class that draws them.
pub(crate) fn install_swatches(light: &Swatch, dark: &Swatch) -> String {
    static SHAPE: std::sync::Once = std::sync::Once::new();
    let class = class_for(light, dark);
    let Some(display) = gtk::gdk::Display::default() else {
        return class;
    };
    SHAPE.call_once(|| load(&display, SHAPE_CSS));
    let fresh = LOADED.with(|loaded| loaded.borrow_mut().insert(class.clone()));
    if fresh {
        load(&display, &rules_for(&class, light, dark));
    }
    class
}

fn install(look: &LabelLook) -> String {
    install_swatches(&look.light, &look.dark)
}

/// A round swatch of a colour a picker offers, drawn in the theme's own variant of it.
pub(crate) fn dot(light: &Swatch, dark: &Swatch) -> gtk::Box {
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("mailcal-label-dot");
    dot.add_css_class(&install_swatches(light, dark));
    dot.set_valign(gtk::Align::Center);
    dot.set_halign(gtk::Align::Center);
    dot
}

fn load(display: &gtk::gdk::Display, css: &str) {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(css);
    gtk::style_context_add_provider_for_display(
        display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

/// A chip that does nothing when pressed: a label named in a list of settings, or in a picker.
pub(crate) fn plain(look: &LabelLook) -> gtk::Label {
    let label = name_label(&look.name);
    label.add_css_class("mailcal-label-chip");
    label.add_css_class(&install(look));
    label.set_valign(gtk::Align::Center);
    label
}

fn name_label(name: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(name));
    label.set_use_markup(false);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label.set_max_width_chars(18);
    label
}

/// One chip that can be pressed, reused for whichever label it is shown for.
struct Chip {
    button: gtk::Button,
    label: gtk::Label,
    class: RefCell<Option<String>>,
    look: Rc<RefCell<Option<LabelLook>>>,
}

impl Chip {
    fn new(focusable: bool, pressed: &Rc<RefCell<Option<Pressed>>>) -> Self {
        let label = name_label("");
        let button = gtk::Button::new();
        button.set_child(Some(&label));
        button.add_css_class("mailcal-label-chip");
        button.set_valign(gtk::Align::Center);
        // A row's chips would otherwise put a tab stop on every row; the row's menu reaches the
        // same labels from the keyboard.
        button.set_focusable(focusable);
        button.set_focus_on_click(false);
        let look = Rc::new(RefCell::new(None));
        let (held, pressed) = (Rc::clone(&look), Rc::clone(pressed));
        button.connect_clicked(move |_| {
            let press = pressed.borrow().clone();
            let look = held.borrow().clone();
            if let (Some(press), Some(look)) = (press, look) {
                press(&look);
            }
        });
        Self {
            button,
            label,
            class: RefCell::new(None),
            look,
        }
    }

    fn show(&self, look: &LabelLook) {
        let class = install(look);
        let previous = self.class.replace(Some(class.clone()));
        if previous.as_ref() != Some(&class) {
            if let Some(previous) = previous {
                self.button.remove_css_class(&previous);
            }
            self.button.add_css_class(&class);
        }
        self.look.replace(Some(look.clone()));
        self.label.set_text(&look.name);
        self.button.set_tooltip_text(Some(&look.name));
        self.button
            .update_property(&[AccessibleProperty::Label(&look.name)]);
        self.button.set_visible(true);
    }
}

/// The chips of a row or of the reading header, built once and drawn into on every bind.
pub(crate) struct Chips {
    root: gtk::Box,
    shown: RefCell<Vec<Chip>>,
    more: gtk::Label,
    focusable: bool,
    pressed: Rc<RefCell<Option<Pressed>>>,
}

impl Chips {
    /// `focusable` chips take the keyboard focus: the header's do, a recycled row's do not.
    pub(crate) fn new(focusable: bool) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        root.set_valign(gtk::Align::Center);
        root.set_halign(gtk::Align::Start);
        let more = gtk::Label::new(None);
        more.add_css_class("mailcal-label-more");
        more.set_visible(false);
        root.append(&more);
        root.set_visible(false);
        Self {
            root,
            shown: RefCell::new(Vec::new()),
            more,
            focusable,
            pressed: Rc::default(),
        }
    }

    pub(crate) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Draws `labels` and, where `more` is above zero, "+N" after them. `pressed` is told the label
    /// of a chip pressed.
    pub(crate) fn show(&self, labels: &[LabelLook], more: u32, pressed: Pressed) {
        self.pressed.replace(Some(pressed));
        let mut chips = self.shown.borrow_mut();
        while chips.len() < labels.len() {
            let chip = Chip::new(self.focusable, &self.pressed);
            let after = chips.last().map(|last| last.button.clone());
            self.root.insert_child_after(&chip.button, after.as_ref());
            chips.push(chip);
        }
        for (chip, look) in chips.iter().zip(labels) {
            chip.show(look);
        }
        for chip in chips.iter().skip(labels.len()) {
            chip.button.set_visible(false);
        }
        self.show_more(more);
        self.root.set_visible(!labels.is_empty() || more > 0);
    }

    fn show_more(&self, more: u32) {
        let count = i64::from(more);
        self.more.set_visible(more > 0);
        if more > 0 {
            self.more.set_text(&l10n::labels_more(count));
            let spoken = l10n::labels_more_description(count);
            self.more.set_tooltip_text(Some(&spoken));
            self.more
                .update_property(&[AccessibleProperty::Label(&spoken)]);
        }
    }

    /// Hides everything, for a row that shows no labels.
    pub(crate) fn clear(&self) {
        for chip in self.shown.borrow().iter() {
            chip.button.set_visible(false);
        }
        self.more.set_visible(false);
        self.root.set_visible(false);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use adw::prelude::*;
    use mailcal_bindings::{LabelLook, Swatch};

    use super::{Chips, class_of, rules_for};

    fn look(id: &str, name: &str, background: &str) -> LabelLook {
        let swatch = |background: &str, text: &str| Swatch {
            background: background.to_owned(),
            text: text.to_owned(),
            border: "#808080".to_owned(),
        };
        LabelLook {
            id: id.to_owned(),
            name: name.to_owned(),
            coloured: true,
            colour: Some(background.to_owned()),
            light: swatch(background, "#000000"),
            dark: swatch("#202020", "#FFFFFF"),
        }
    }

    #[test]
    fn two_labels_of_one_colour_share_a_class_and_two_colours_do_not() {
        let (a, b) = (look("a", "A", "#AABBCC"), look("b", "B", "#aabbcc"));
        assert_eq!(class_of(&a), class_of(&b));
        assert_ne!(class_of(&a), class_of(&look("c", "C", "#112233")));
    }

    #[test]
    fn the_rules_carry_the_light_swatch_and_the_dark_one_under_the_dark_preference() {
        let one = look("a", "A", "#AABBCC");
        let rules = rules_for("x", &one.light, &one.dark);
        assert!(rules.contains(".x { background-color: #AABBCC; color: #000000;"));
        assert!(rules.contains("prefers-color-scheme: dark"));
        assert!(rules.contains("background-color: #202020; color: #FFFFFF;"));
    }

    /// A row's chips are reused: showing fewer labels hides the rest, and "+N" follows `more`.
    pub(crate) fn chips_follow_the_labels_they_are_shown() {
        let chips = Chips::new(false);
        let pressed = std::rc::Rc::new(|_: &LabelLook| {});
        chips.show(
            &[look("a", "Work", "#AABBCC"), look("b", "Home", "#112233")],
            3,
            pressed.clone(),
        );
        assert!(chips.widget().is_visible());
        let shown = || {
            let mut visible = 0;
            let mut child = chips.widget().first_child();
            while let Some(widget) = child {
                visible += usize::from(widget.is_visible());
                child = widget.next_sibling();
            }
            visible
        };
        assert_eq!(shown(), 3, "two chips and the +3");
        chips.show(&[look("a", "Work", "#AABBCC")], 0, pressed.clone());
        assert_eq!(shown(), 1);
        chips.show(&[], 0, pressed);
        assert!(!chips.widget().is_visible());
    }
}
