//! Shared chrome for transient Linux windows.

use adw::prelude::*;

/// Builds a modal whose title is rendered by its client-side title bar exactly once.
pub(super) fn new(
    parent: &impl IsA<gtk::Window>,
    title: &str,
    width: i32,
    height: Option<i32>,
) -> (gtk::Window, adw::HeaderBar) {
    let window = gtk::Window::builder()
        .title(title)
        .transient_for(parent)
        .modal(true)
        .default_width(width)
        .build();
    if let Some(height) = height {
        window.set_default_height(height);
    }
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(title, "")));
    window.set_titlebar(Some(&header));
    window.add_controller(escape_closes());
    super::nextcloud_flight::wake_on_return(&window);
    (window, header)
}

/// Presents a modal over its parent, waiting for the parent to be on screen first. A Wayland
/// compositor ignores a parent that has not drawn its first frame (wlroots drops it outright), and
/// GTK does not name the parent again later: a modal presented at launch (the first-account
/// screen) would map parentless, and the compositor would place it as a window of its own beside
/// the app instead of over it. GTK maps a window well before it draws, so this waits for the end
/// of the first frame the parent is laid out in, which is the frame it is drawn in.
pub(super) fn present(window: &gtk::Window) {
    let Some(parent) = window.transient_for().filter(|parent| parent.width() == 0) else {
        window.present();
        return;
    };
    let pending = window.downgrade();
    let after_frames = move |parent: &gtk::Window| {
        let Some(clock) = parent.frame_clock() else {
            return;
        };
        let parent = parent.clone();
        let pending = pending.clone();
        let laid_out = parent.clone();
        until(
            &clock,
            |clock, handler| clock.connect_after_paint(handler),
            move || laid_out.width() > 0,
            move |_| {
                // Gone, or moved under another parent, while it waited: nothing left to show.
                if let Some(window) = pending.upgrade()
                    && window.transient_for().as_ref() == Some(&parent)
                {
                    window.present();
                }
            },
        );
    };
    if parent.is_realized() {
        after_frames(&parent);
    } else {
        until(
            &parent,
            |parent, handler| parent.connect_realize(handler),
            || true,
            after_frames,
        );
    }
}

/// Whether `window` is waiting in [`present`] for its parent to draw: not shown yet, and not
/// closed.
pub(super) fn is_waiting(window: &gtk::Window) -> bool {
    !window.is_visible()
        && window
            .transient_for()
            .is_some_and(|parent| parent.width() == 0)
}

/// Runs `action` on the first emission of a signal at which `ready` holds, and stops listening.
fn until<T: IsA<gtk::glib::Object>>(
    object: &T,
    connect: impl FnOnce(&T, Box<dyn Fn(&T)>) -> gtk::glib::SignalHandlerId,
    ready: impl Fn() -> bool + 'static,
    action: impl Fn(&T) + 'static,
) {
    let handler = std::rc::Rc::new(std::cell::Cell::new(None::<gtk::glib::SignalHandlerId>));
    let own = handler.clone();
    handler.set(Some(connect(
        object,
        Box::new(move |object| {
            if ready()
                && let Some(id) = own.take()
            {
                object.disconnect(id);
                action(object);
            }
        }),
    )));
}

/// Escape closes a modal as its close button does: through `close-request`, so a modal that keeps
/// something on close keeps it here too, and one that refuses to close refuses this as well. A
/// plain `GtkWindow` binds no key to closing. Bubble phase, so a field or popover inside that uses
/// Escape itself gets it first.
fn escape_closes() -> gtk::ShortcutController {
    let keys = gtk::ShortcutController::new();
    keys.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("Escape"),
        Some(gtk::NamedAction::new("window.close")),
    ));
    keys
}

#[cfg(test)]
pub(crate) mod tests {
    use adw::prelude::*;

    pub(crate) fn a_modal_renders_its_title_in_native_chrome_only() {
        let parent = gtk::Window::new();
        let (window, header) = super::new(&parent, "One title", 420, Some(240));
        let body = gtk::Label::new(Some("Dialog body"));
        window.set_child(Some(&body));

        assert_eq!(window.title().as_deref(), Some("One title"));
        assert_eq!(
            window.titlebar().as_ref(),
            Some(header.upcast_ref::<gtk::Widget>())
        );
        assert_eq!(
            window
                .child()
                .and_downcast::<gtk::Label>()
                .expect("modal body")
                .text(),
            "Dialog body"
        );
    }

    /// Puts `window` on screen as the app's own window is at launch, drawn, so that a modal over it
    /// shows at once (`super::present`).
    pub(crate) fn on_screen(window: &impl IsA<gtk::Window>) {
        let window = window.upcast_ref::<gtk::Window>();
        window.present();
        settle(|| window.width() > 0);
        assert!(window.width() > 0, "the window never drew");
    }

    fn settle(ready: impl Fn() -> bool) {
        let context = gtk::glib::MainContext::default();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !ready() && std::time::Instant::now() < deadline {
            if !context.iteration(false) {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }

    pub(crate) fn a_modal_presented_before_its_parent_waits_for_it() {
        let parent = gtk::Window::new();
        let (window, _) = super::new(&parent, "First account", 420, None);
        super::present(&window);
        assert!(!window.is_visible(), "shown before its parent is on screen");

        on_screen(&parent);
        settle(|| window.is_mapped());
        assert!(window.is_mapped(), "not shown once its parent was");
        window.destroy();
        parent.destroy();
    }

    pub(crate) fn escape_closes_a_modal_as_its_close_button_does() {
        let parent = gtk::Window::new();
        let (window, _) = super::new(&parent, "Closes on Escape", 420, None);
        let bindings: Vec<(String, String)> = window
            .observe_controllers()
            .into_iter()
            .filter_map(|controller| controller.ok()?.downcast::<gtk::ShortcutController>().ok())
            .flat_map(|keys| {
                keys.iter::<gtk::glib::Object>()
                    .filter_map(|item| item.ok()?.downcast::<gtk::Shortcut>().ok())
                    .collect::<Vec<_>>()
            })
            .filter_map(|shortcut| {
                Some((
                    shortcut.trigger()?.to_str().to_string(),
                    shortcut.action()?.to_str().to_string(),
                ))
            })
            .collect();
        assert!(
            bindings.contains(&("Escape".to_owned(), "action(window.close)".to_owned())),
            "{bindings:?}"
        );
    }
}
