//! Where the next popover points: the block a click opened, or the slot a drag drew; and keeping
//! a popover at its content's size.
//!
//! The grid knows the rectangle and the model does not, so the surface that is clicked sets it here
//! just before it sends its input, and the pane takes it when it presents the popover. One window,
//! one main thread: a thread-local is the whole of the hand-over.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use adw::prelude::*;
use gtk::glib::WeakRef;

thread_local! {
    static NEXT: RefCell<Option<(WeakRef<gtk::Widget>, gtk::gdk::Rectangle)>> =
        const { RefCell::new(None) };
}

/// Points the next popover at `rect` in `widget`'s coordinates.
pub(super) fn set(widget: &impl IsA<gtk::Widget>, rect: gtk::gdk::Rectangle) {
    let widget: gtk::Widget = widget.clone().upcast();
    NEXT.with(|next| next.replace(Some((widget.downgrade(), rect))));
}

/// Points the next popover at the middle of `widget`, for a control with no rectangle to give.
pub(super) fn set_widget(widget: &impl IsA<gtk::Widget>) {
    let (width, height) = (widget.width(), widget.height());
    set(
        widget,
        gtk::gdk::Rectangle::new(0, 0, width.max(1), height.max(1)),
    );
}

/// Where the next popover goes: parented to `host`, pointing at the rectangle set last, moved into
/// `host`'s coordinates; at the middle of `host` when none was set or its widget has gone.
///
/// The popover hangs off `host` rather than off the widget clicked because the grid's hit targets
/// and the month's chips are rebuilt on every new page, and a popover is torn down with its parent.
/// A rectangle outside `host` keeps its own widget only when that is a button outside `host` (the
/// New event button in the header bar), which is not rebuilt.
pub(super) fn take(host: &gtk::Widget) -> (gtk::Widget, gtk::gdk::Rectangle) {
    let set = NEXT
        .with(RefCell::take)
        .and_then(|(widget, rect)| widget.upgrade().map(|widget| (widget, rect)))
        .filter(|(widget, _)| widget.is_mapped());
    let Some((widget, rect)) = set else {
        return (host.clone(), middle(host));
    };
    if let Some(moved) =
        moved_into(&widget, &rect, host).filter(|moved| moved.intersect(&whole(host)).is_some())
    {
        return (host.clone(), moved);
    }
    // Outside `host`: only a control that is never rebuilt, such as the New event button, keeps
    // the popover; anything else points at the middle of `host`.
    if widget.is::<gtk::Button>() && !widget.is_ancestor(host) {
        (widget, rect)
    } else {
        (host.clone(), middle(host))
    }
}

/// Forgets a rectangle no popover followed, so a later one does not point at it.
pub(super) fn clear() {
    NEXT.with(RefCell::take);
}

/// Keeps `popover` at its content's size as that grows (attendees asked for, an invitee added, a
/// reason shown).
///
/// GTK lays a popover out at the size its surface already has, and closes it when the content no
/// longer fits; only its parent's layout manager presents it at a new size, and the calendar's
/// surfaces are a `gtk::Stack`, which has none. So each frame presents it first, in the update
/// phase that comes before the layout; with nothing changed, that is a no-op.
pub(super) fn follow_content_size(popover: &gtk::Popover) {
    let handler = Rc::new(Cell::new(
        None::<(gtk::gdk::FrameClock, gtk::glib::SignalHandlerId)>,
    ));
    {
        let handler = Rc::clone(&handler);
        popover.connect_realize(move |popover| {
            let Some(clock) = popover.frame_clock() else {
                return;
            };
            let weak = popover.downgrade();
            let id = clock.connect_update(move |_| {
                if let Some(popover) = weak.upgrade() {
                    popover.present();
                }
            });
            handler.set(Some((clock, id)));
        });
    }
    popover.connect_unrealize(move |_| {
        if let Some((clock, id)) = handler.take() {
            clock.disconnect(id);
        }
    });
}

fn whole(widget: &gtk::Widget) -> gtk::gdk::Rectangle {
    gtk::gdk::Rectangle::new(0, 0, widget.width().max(1), widget.height().max(1))
}

fn middle(widget: &gtk::Widget) -> gtk::gdk::Rectangle {
    gtk::gdk::Rectangle::new(widget.width() / 2, widget.height() / 3, 1, 1)
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "widget coordinates are a few thousand pixels at most"
)]
fn moved_into(
    widget: &gtk::Widget,
    rect: &gtk::gdk::Rectangle,
    host: &gtk::Widget,
) -> Option<gtk::gdk::Rectangle> {
    let origin = gtk::graphene::Point::new(rect.x() as f32, rect.y() as f32);
    let moved = widget.compute_point(host, &origin)?;
    Some(gtk::gdk::Rectangle::new(
        moved.x().round() as i32,
        moved.y().round() as i32,
        rect.width(),
        rect.height(),
    ))
}

/// A painted rectangle as GTK's whole pixels, never empty.
pub(super) fn rectangle(rect: &super::paint::Rect) -> gtk::gdk::Rectangle {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a block on screen is a few thousand pixels at most"
    )]
    let whole = |value: f64| value.round() as i32;
    gtk::gdk::Rectangle::new(
        whole(rect.x),
        whole(rect.y),
        whole(rect.width).max(1),
        whole(rect.height).max(1),
    )
}

#[cfg(test)]
mod tests {
    use super::{super::paint::Rect, rectangle};

    #[test]
    fn a_painted_rectangle_rounds_to_whole_pixels() {
        let at = rectangle(&Rect {
            x: 10.4,
            y: 20.5,
            width: 30.6,
            height: 40.2,
        });
        assert_eq!((at.x(), at.y(), at.width(), at.height()), (10, 21, 31, 40));
    }

    #[test]
    fn a_sliver_is_never_empty() {
        let at = rectangle(&Rect {
            x: 0.0,
            y: 0.0,
            width: 0.2,
            height: 0.0,
        });
        assert_eq!((at.width(), at.height()), (1, 1));
    }
}
