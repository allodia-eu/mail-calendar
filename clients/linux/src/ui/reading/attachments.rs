//! The reading pane's attachment rows: one per part, each naming the file its controls act on.

use adw::prelude::*;
use gtk::{accessible::Property as AccessibleProperty, glib};
use mailcal_bindings::AttachmentRow;

use super::{AppInput, ReadingPane, ReadingSource};
use crate::l10n;

/// What an attachment row draws: its id, name, media type and size.
pub(super) type AttachmentFacts = (u32, String, String, u64);

impl ReadingPane {
    pub(super) fn render_attachments(
        &self,
        rows: &[AttachmentRow],
        sender: &relm4::Sender<AppInput>,
    ) {
        let facts: Vec<AttachmentFacts> = rows
            .iter()
            .map(|row| {
                (
                    row.id,
                    row.file_name.clone(),
                    row.media_type.clone(),
                    row.size,
                )
            })
            .collect();
        if *self.attachments_shown.borrow() == facts {
            return;
        }
        self.attachments_shown.replace(facts);
        while let Some(child) = self.attachments.first_child() {
            self.attachments.remove(&child);
        }
        if rows.is_empty() {
            return;
        }
        let group = adw::PreferencesGroup::builder()
            .title(l10n::attachments_title())
            .build();
        if mailcal_bindings::save::attachments_offer_save_all(
            u32::try_from(rows.len()).unwrap_or(u32::MAX),
        ) {
            group.set_header_suffix(Some(&save_all_button(&self.window, &self.source, sender)));
        }
        for attachment in rows {
            group.add(&attachment_row(
                attachment,
                &self.window,
                &self.source,
                sender,
            ));
        }
        self.attachments.append(&group);
    }
}

pub(super) fn attachment_row(
    attachment: &AttachmentRow,
    window: &gtk::Window,
    source: &ReadingSource,
    sender: &relm4::Sender<AppInput>,
) -> adw::ActionRow {
    // Setters, not the property builder: `g_object_new` applies properties in its own order, so
    // `.use_markup(false)` written last still lands after the title: and a file called
    // `Q3 & Q4.pdf` has already been parsed as markup once by then (`../../../AGENTS.md` →
    // Client conventions). The name is the sender's text.
    let row = crate::ui::mailbox::plain_text_row();
    row.set_title(&attachment.file_name);
    row.set_subtitle(&format!(
        "{} · {}",
        attachment.media_type,
        glib::format_size(attachment.size)
    ));
    let open = attachment_button(l10n::action_open(), &attachment.file_name);
    let input_sender = sender.clone();
    let id = attachment.id;
    let file_name = attachment.file_name.clone();
    let reader = source.clone();
    open.connect_clicked(move |_| {
        input_sender.emit(AppInput::OpenAttachment {
            source: reader.clone(),
            id,
            file_name: file_name.clone(),
        });
    });
    row.add_suffix(&open);

    let save = attachment_button(l10n::action_save(), &attachment.file_name);
    let input_sender = sender.clone();
    let id = attachment.id;
    let file_name = attachment.file_name.clone();
    // Weak: the window holds this row.
    let parent = window.downgrade();
    let reader = source.clone();
    save.connect_clicked(move |_| {
        let Some(parent) = parent.upgrade() else {
            return;
        };
        let dialog = gtk::FileDialog::builder().initial_name(&file_name).build();
        let input_sender = input_sender.clone();
        let source = reader.clone();
        glib::MainContext::default().spawn_local(async move {
            if let Ok(file) = dialog.save_future(Some(&parent)).await
                && let Some(path) = file.path()
            {
                input_sender.emit(AppInput::SaveAttachment {
                    source,
                    id,
                    destination: path,
                });
            }
        });
    });
    row.add_suffix(&save);
    row
}

/// Save all, in the attachment group's header: every file into a folder the user picks. From the
/// folder being chosen until the files are written it holds, with a spinner beside its label
/// (`../../../docs/waiting.md`).
pub(super) fn save_all_button(
    window: &gtk::Window,
    source: &ReadingSource,
    sender: &relm4::Sender<AppInput>,
) -> gtk::Button {
    let button = gtk::Button::with_label(l10n::action_save_all());
    // Its child is swapped while it runs, so the name is set rather than read from a label.
    button.update_property(&[AccessibleProperty::Label(l10n::action_save_all())]);
    button.set_valign(gtk::Align::Center);
    let input_sender = sender.clone();
    // Weak: the window holds this button.
    let parent = window.downgrade();
    let reader = source.clone();
    button.connect_clicked(move |button| {
        let Some(parent) = parent.upgrade() else {
            return;
        };
        let dialog = gtk::FileDialog::new();
        let input_sender = input_sender.clone();
        let source = reader.clone();
        let button = button.downgrade();
        glib::MainContext::default().spawn_local(async move {
            let Ok(folder) = dialog.select_folder_future(Some(&parent)).await else {
                return;
            };
            let Some(directory) = folder.path() else {
                return;
            };
            let (done, finished) = futures::channel::oneshot::channel();
            if let Some(button) = button.upgrade() {
                show_running(&button, true);
            }
            input_sender.emit(AppInput::SaveAllAttachments {
                source,
                directory,
                done,
            });
            let _ = finished.await;
            // The pane may have moved to another message meanwhile and dropped this button.
            if let Some(button) = button.upgrade() {
                show_running(&button, false);
            }
        });
    });
    button
}

/// Draws Save all as running (held, a spinner before its label) or as it was.
fn show_running(button: &gtk::Button, running: bool) {
    let text = gtk::Label::new(Some(l10n::action_save_all()));
    if running {
        let spinner = adw::Spinner::new();
        spinner.set_valign(gtk::Align::Center);
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        content.append(&spinner);
        content.append(&text);
        button.set_child(Some(&content));
    } else {
        button.set_child(Some(&text));
    }
    button.set_sensitive(!running);
}

/// One attachment's Open or Save, named for the file it acts on.
///
/// A message can carry several, so the bare verb is the same word repeated down the list; and it
/// collides with every other Save on screen. The pattern is the recipient pill's.
pub(super) fn attachment_button(label: &str, file_name: &str) -> gtk::Button {
    let button = gtk::Button::with_label(label);
    // Description, not Label: a button built with a label carries a `labelled-by` relation to it,
    // which wins over the Label property; so the name stays the verb whatever we set, and the
    // file has to arrive as the supplementary half (`../../../docs/calendar.md` §4 notes the same
    // split). A message can carry several attachments, and "Save, button" three times over says
    // nothing about which file.
    button.update_property(&[AccessibleProperty::Description(file_name)]);
    button
}
