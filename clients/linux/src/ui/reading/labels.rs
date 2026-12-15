//! The labels a message carries, in its reading header (`docs/labels.md`, rule 21), and the
//! overflow item that opens the picker over it (rule 27).

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::LabelLook;

use super::{AppInput, ReadingSource};
use crate::{
    l10n,
    ui::{
        label_chip::Chips,
        label_picker::{LabelInput, request_for_reader},
    },
};

/// Every label the open message carries, as chips; a press searches for the label.
pub(super) struct HeaderLabels {
    chips: Chips,
    shown: RefCell<Option<(String, Vec<LabelLook>)>>,
}

impl HeaderLabels {
    pub(super) fn new() -> Self {
        Self {
            chips: Chips::new(true),
            shown: RefCell::new(None),
        }
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        self.chips.widget()
    }

    /// Draws `labels` of a message of `account`, unless they are the ones already drawn.
    pub(super) fn show(
        &self,
        account: &str,
        labels: &[LabelLook],
        sender: &relm4::Sender<AppInput>,
    ) {
        let now = (account.to_owned(), labels.to_vec());
        if self.shown.borrow().as_ref() == Some(&now) {
            return;
        }
        let (input, account) = (sender.clone(), account.to_owned());
        self.chips.show(
            labels,
            0,
            Rc::new(move |label| {
                input.emit(AppInput::Label(LabelInput::Search {
                    account: account.clone(),
                    label: label.id.clone(),
                    name: label.name.clone(),
                }));
            }),
        );
        self.shown.replace(Some(now));
    }

    pub(super) fn clear(&self) {
        self.chips.clear();
        self.shown.replace(None);
    }
}

/// The overflow's Labels… item: closes the menu and opens the picker over the open message. It is
/// drawn only where the message's account offers labels.
pub(super) fn labels_item(source: &ReadingSource, sender: &relm4::Sender<AppInput>) -> gtk::Button {
    let item = gtk::Button::with_label(l10n::action_labels());
    item.add_css_class("flat");
    item.set_visible(false);
    let (input, source) = (sender.clone(), source.clone());
    item.connect_clicked(move |button| {
        if let Some(popover) = button
            .ancestor(gtk::Popover::static_type())
            .and_downcast::<gtk::Popover>()
        {
            popover.popdown();
        }
        request_for_reader(button, &source, &input);
    });
    item
}
