//! Where a widget is drawn, in its window's own space: what a pointer on that window takes.

use adw::prelude::*;
use gtk::gdk;

/// `widget`'s rectangle in its root window's logical pixels, rounded.
///
/// A widget inside a popover is on a surface of its own, placed by the compositor, so its bounds
/// against the root say nothing about where it is drawn. It is measured in its popover, then moved
/// by where each popup sits on its parent surface, out to the window.
pub(super) fn in_window(widget: &gtk::Widget) -> Option<[f64; 4]> {
    let mut native = widget.native()?;
    let bounds = widget.compute_bounds(native.upcast_ref::<gtk::Widget>())?;
    let (mut x, mut y) = (f64::from(bounds.x()), f64::from(bounds.y()));
    while let Some(popover) = native.downcast_ref::<gtk::Popover>() {
        let popup = native.surface()?.downcast::<gdk::Popup>().ok()?;
        let parent = popover.parent()?.native()?;
        let (inner_x, inner_y) = native.surface_transform();
        let (outer_x, outer_y) = parent.surface_transform();
        x += inner_x + f64::from(popup.position_x()) - outer_x;
        y += inner_y + f64::from(popup.position_y()) - outer_y;
        native = parent;
    }
    Some([
        x.round(),
        y.round(),
        f64::from(bounds.width()).round(),
        f64::from(bounds.height()).round(),
    ])
}
