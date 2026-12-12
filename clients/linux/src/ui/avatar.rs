//! Contract-compliant sender and contact avatars for GTK surfaces.

use std::{
    cell::{Cell, RefCell},
    f64::consts::TAU,
    rc::Rc,
};

use adw::prelude::*;
use gtk::gdk::prelude::GdkCairoContextExt;
use mailcal_bindings::Avatar;

use crate::ui::icons;

/// Client-owned avatar data, equatable so a photo arriving rebuilds only the affected row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AvatarData {
    pub(crate) initials: String,
    light: Swatch,
    dark: Swatch,
    image_path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Swatch {
    background: String,
    text: String,
    border: String,
}

impl From<&Avatar> for AvatarData {
    fn from(value: &Avatar) -> Self {
        Self {
            initials: value.initials.clone(),
            light: Swatch {
                background: value.light.background.clone(),
                text: value.light.text.clone(),
                border: value.light.border.clone(),
            },
            dark: Swatch {
                background: value.dark.background.clone(),
                text: value.dark.text.clone(),
                border: value.dark.border.clone(),
            },
            image_path: value.image_path.clone(),
        }
    }
}

/// A replaceable avatar used by the reading header.
pub(crate) struct Slot {
    root: gtk::Box,
    rendered: RefCell<Option<AvatarData>>,
    size: i32,
}

impl Slot {
    pub(crate) fn new(size: i32) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_valign(gtk::Align::Start);
        root.set_visible(false);
        Self {
            root,
            rendered: RefCell::new(None),
            size,
        }
    }

    pub(crate) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    pub(crate) fn set(&self, avatar: &AvatarData) {
        if self.rendered.borrow().as_ref() == Some(avatar) {
            return;
        }
        while let Some(child) = self.root.first_child() {
            self.root.remove(&child);
        }
        self.root.append(&view(avatar, self.size));
        self.root.set_visible(true);
        *self.rendered.borrow_mut() = Some(avatar.clone());
    }

    pub(crate) fn clear(&self) {
        self.root.set_visible(false);
        *self.rendered.borrow_mut() = None;
    }
}

/// The most pictures kept decoded at once.
const PICTURES_KEPT: usize = 256;

thread_local! {
    /// Decoded photos by path. A path names its picture's content, so an entry never goes stale,
    /// and a recycled list row that shows a sender again does not read the disk again.
    static PICTURES: RefCell<std::collections::HashMap<String, Option<gtk::gdk_pixbuf::Pixbuf>>> =
        RefCell::new(std::collections::HashMap::new());
    /// Every avatar that follows the colour scheme, weakly, behind the one handler.
    static FOLLOWING: RefCell<Vec<gtk::glib::WeakRef<gtk::DrawingArea>>> =
        const { RefCell::new(Vec::new()) };
}

fn picture(path: &str) -> Option<gtk::gdk_pixbuf::Pixbuf> {
    PICTURES.with(|pictures| {
        let mut pictures = pictures.borrow_mut();
        if pictures.len() >= PICTURES_KEPT && !pictures.contains_key(path) {
            pictures.clear();
        }
        pictures
            .entry(path.to_owned())
            .or_insert_with(|| gtk::gdk_pixbuf::Pixbuf::from_file(path).ok())
            .clone()
    })
}

/// Redraws `area` when the colour scheme flips. One handler serves every avatar, since a list
/// builds avatars as it scrolls and a handler per avatar would outlive each of them.
fn redraw_with_scheme(area: &gtk::DrawingArea) {
    static CONNECTED: std::sync::Once = std::sync::Once::new();
    CONNECTED.call_once(|| {
        adw::StyleManager::default().connect_dark_notify(|_| {
            FOLLOWING.with(|following| {
                following.borrow_mut().retain(|area| {
                    area.upgrade()
                        .inspect(gtk::prelude::WidgetExt::queue_draw)
                        .is_some()
                });
            });
        });
    });
    FOLLOWING.with(|following| {
        let mut following = following.borrow_mut();
        // Dropped avatars leave once the list has doubled, so this stays linear overall.
        if following.len() >= 64 && following.len().is_power_of_two() {
            following.retain(|area| area.upgrade().is_some());
        }
        following.push(area.downgrade());
    });
}

/// How many avatars still follow the colour scheme.
#[cfg(test)]
pub(crate) fn following() -> usize {
    FOLLOWING.with(|following| {
        following
            .borrow_mut()
            .retain(|area| area.upgrade().is_some());
        following.borrow().len()
    })
}

/// Whether `path`'s picture is held decoded.
#[cfg(test)]
pub(crate) fn picture_cached(path: &str) -> bool {
    PICTURES.with(|pictures| pictures.borrow().contains_key(path))
}

/// Draws a circular photo or the core's monogram, hidden from assistive technology.
pub(crate) fn view(avatar: &AvatarData, size: i32) -> gtk::Widget {
    circle(avatar, size, None)
}

/// The avatar's circle with `glyph` in place of a photo or initials: a room is not a person.
pub(crate) fn glyph_view(avatar: &AvatarData, size: i32, glyph: &'static str) -> gtk::Widget {
    circle(avatar, size, Some(glyph))
}

fn circle(avatar: &AvatarData, size: i32, glyph: Option<&'static str>) -> gtk::Widget {
    let pixbuf = if glyph.is_some() {
        None
    } else {
        avatar.image_path.as_deref().and_then(picture)
    };
    let glyph = glyph.or((avatar.initials.is_empty() && pixbuf.is_none()).then_some(icons::PERSON));
    let mut drawn = avatar.clone();
    if glyph.is_some() {
        drawn.initials.clear();
    }
    let area = gtk::DrawingArea::builder()
        .accessible_role(gtk::AccessibleRole::Presentation)
        .content_width(size)
        .content_height(size)
        .build();
    let glyph = glyph.map(|name| {
        let image = gtk::Image::builder()
            .accessible_role(gtk::AccessibleRole::Presentation)
            .icon_name(name)
            .build();
        image.set_pixel_size(size / 2);
        image
    });
    // The glyph follows the scheme with the circle: each redraw picks the swatch it is drawn on.
    let tinted = glyph.as_ref().map(ObjectExt::downgrade);
    area.set_draw_func(move |_, context, width, height| {
        draw(context, width, height, &drawn, pixbuf.as_ref());
        if let Some(image) = tinted.as_ref().and_then(gtk::glib::WeakRef::upgrade) {
            super::avatar_tint::tint(&image, &swatch(&drawn).text);
        }
    });
    redraw_with_scheme(&area);

    if let Some(glyph) = glyph {
        let overlay = gtk::Overlay::builder()
            .accessible_role(gtk::AccessibleRole::Presentation)
            .child(&area)
            .build();
        overlay.add_overlay(&glyph);
        return overlay.upcast();
    }
    area.upcast()
}

/// The fixed desktop unread column: a presentational dot, drawn or not.
pub(crate) struct UnreadDot {
    area: gtk::DrawingArea,
    unread: Rc<Cell<bool>>,
}

impl UnreadDot {
    pub(crate) fn new() -> Self {
        let unread = Rc::new(Cell::new(false));
        let area = gtk::DrawingArea::builder()
            .accessible_role(gtk::AccessibleRole::Presentation)
            .content_width(8)
            .content_height(8)
            .build();
        let shown = Rc::clone(&unread);
        area.set_draw_func(move |_, context, width, height| {
            if shown.get() {
                context.set_source_rgb(0.13, 0.48, 0.84);
                context.arc(
                    f64::from(width) / 2.0,
                    f64::from(height) / 2.0,
                    f64::from(width.min(height)) / 2.0,
                    0.0,
                    TAU,
                );
                let _ = context.fill();
            }
        });
        area.set_valign(gtk::Align::Center);
        Self { area, unread }
    }

    pub(crate) fn widget(&self) -> &gtk::DrawingArea {
        &self.area
    }

    pub(crate) fn set(&self, unread: bool) {
        if self.unread.replace(unread) != unread {
            self.area.queue_draw();
        }
    }
}

/// What a [`Face`] draws.
struct Drawn {
    avatar: AvatarData,
    pixbuf: Option<gtk::gdk_pixbuf::Pixbuf>,
}

/// An avatar that is drawn again in place, for a list row that is bound to another sender: the
/// widgets stay, and the next [`Face::set`] changes what the one drawing area paints.
pub(crate) struct Face {
    root: gtk::Overlay,
    area: gtk::DrawingArea,
    glyph: gtk::Image,
    drawn: Rc<RefCell<Option<Drawn>>>,
}

impl Face {
    pub(crate) fn new() -> Self {
        let area = gtk::DrawingArea::builder()
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        let drawn: Rc<RefCell<Option<Drawn>>> = Rc::default();
        let held = Rc::clone(&drawn);
        area.set_draw_func(move |_, context, width, height| {
            if let Some(drawn) = held.borrow().as_ref() {
                draw(context, width, height, &drawn.avatar, drawn.pixbuf.as_ref());
            }
        });
        redraw_with_scheme(&area);
        let glyph = gtk::Image::builder()
            .accessible_role(gtk::AccessibleRole::Presentation)
            .icon_name(icons::PERSON)
            .build();
        let root = gtk::Overlay::builder()
            .accessible_role(gtk::AccessibleRole::Presentation)
            .child(&area)
            .build();
        root.add_overlay(&glyph);
        Self {
            root,
            area,
            glyph,
            drawn,
        }
    }

    pub(crate) fn widget(&self) -> &gtk::Overlay {
        &self.root
    }

    /// Draws `avatar` at `size`, doing nothing for what is drawn already.
    pub(crate) fn set(&self, avatar: &AvatarData, size: i32) {
        if self.area.content_width() != size {
            self.area.set_content_width(size);
            self.area.set_content_height(size);
            self.glyph.set_pixel_size(size / 2);
        }
        if self
            .drawn
            .borrow()
            .as_ref()
            .is_some_and(|drawn| &drawn.avatar == avatar)
        {
            return;
        }
        let pixbuf = avatar.image_path.as_deref().and_then(picture);
        self.glyph
            .set_visible(avatar.initials.is_empty() && pixbuf.is_none());
        self.drawn.replace(Some(Drawn {
            avatar: avatar.clone(),
            pixbuf,
        }));
        self.area.queue_draw();
    }
}

fn draw(
    context: &gtk::cairo::Context,
    width: i32,
    height: i32,
    avatar: &AvatarData,
    pixbuf: Option<&gtk::gdk_pixbuf::Pixbuf>,
) {
    let swatch = swatch(avatar);
    let center_x = f64::from(width) / 2.0;
    let center_y = f64::from(height) / 2.0;
    let radius = f64::from(width.min(height)) / 2.0 - 1.0;
    context.arc(center_x, center_y, radius, 0.0, TAU);
    if let Some(pixbuf) = pixbuf {
        let _ = context.save();
        context.clip();
        let scale = (f64::from(width) / f64::from(pixbuf.width()))
            .max(f64::from(height) / f64::from(pixbuf.height()));
        context.translate(
            (f64::from(width) - f64::from(pixbuf.width()) * scale) / 2.0,
            (f64::from(height) - f64::from(pixbuf.height()) * scale) / 2.0,
        );
        context.scale(scale, scale);
        context.set_source_pixbuf(pixbuf, 0.0, 0.0);
        let _ = context.paint();
        let _ = context.restore();
    } else {
        let background = rgb(&swatch.background).unwrap_or((0.35, 0.35, 0.35));
        context.set_source_rgb(background.0, background.1, background.2);
        let _ = context.fill();
        if !avatar.initials.is_empty() {
            let text = rgb(&swatch.text).unwrap_or((1.0, 1.0, 1.0));
            context.set_source_rgb(text.0, text.1, text.2);
            context.select_font_face(
                "sans",
                gtk::cairo::FontSlant::Normal,
                gtk::cairo::FontWeight::Bold,
            );
            context.set_font_size(f64::from(width.min(height)) * 0.38);
            if let Ok(extents) = context.text_extents(&avatar.initials) {
                context.move_to(
                    center_x - extents.width() / 2.0 - extents.x_bearing(),
                    center_y - extents.height() / 2.0 - extents.y_bearing(),
                );
                let _ = context.show_text(&avatar.initials);
            }
        }
    }
    border_path(context, center_x, center_y, radius);
    let edge = rgb(&swatch.border).unwrap_or((0.2, 0.2, 0.2));
    context.set_source_rgb(edge.0, edge.1, edge.2);
    context.set_line_width(2.0);
    let _ = context.stroke();
}

/// The colours for the scheme the app is drawn in.
fn swatch(avatar: &AvatarData) -> &Swatch {
    if adw::StyleManager::default().is_dark() {
        &avatar.dark
    } else {
        &avatar.light
    }
}

fn border_path(context: &gtk::cairo::Context, center_x: f64, center_y: f64, radius: f64) {
    context.new_path();
    context.arc(center_x, center_y, radius, 0.0, TAU);
}

fn rgb(hex: &str) -> Option<(f64, f64, f64)> {
    let hex = hex.strip_prefix('#')?;
    (hex.len() == 6).then_some((
        f64::from(u8::from_str_radix(&hex[0..2], 16).ok()?) / 255.0,
        f64::from(u8::from_str_radix(&hex[2..4], 16).ok()?) / 255.0,
        f64::from(u8::from_str_radix(&hex[4..6], 16).ok()?) / 255.0,
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use adw::prelude::*;
    use gtk::cairo::{Context, Format, ImageSurface, PathSegment};

    /// A list builds an avatar for every row it scrolls past, so one that is no longer shown must
    /// leave nothing behind on the global style manager, and a photo is read from disk once.
    pub(crate) fn a_scrolled_past_avatar_leaves_nothing_behind() {
        let blank = super::AvatarData::from(&crate::ui::model::blank_avatar());
        let before = super::following();
        for _ in 0..500 {
            drop(super::view(&blank, 36));
        }
        assert!(
            super::following() <= before + 128,
            "{} entries, from {before}, for avatars nobody shows",
            super::following()
        );

        let directory = tempfile::TempDir::new().expect("a directory for the picture");
        let path = directory.path().join("photo.png");
        gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, true, 8, 4, 4)
            .expect("a pixbuf")
            .savev(&path, "png", &[])
            .expect("a picture on disk");
        let path = path.to_string_lossy().into_owned();
        let mut photo = blank.clone();
        photo.image_path = Some(path.clone());
        drop(super::view(&photo, 36));
        std::fs::remove_file(&path).expect("remove the picture");
        assert!(super::picture_cached(&path));
        assert!(
            super::picture(&path).is_some(),
            "a rebind shows the picture without reading the disk"
        );
    }

    pub(crate) fn avatars_and_unread_dots_are_presentational() {
        let avatar = super::AvatarData::from(&crate::ui::model::blank_avatar());
        assert_eq!(
            super::view(&avatar, 36).accessible_role(),
            gtk::AccessibleRole::Presentation
        );
        assert_eq!(
            super::UnreadDot::new().widget().accessible_role(),
            gtk::AccessibleRole::Presentation
        );
    }

    #[test]
    fn avatar_border_does_not_continue_the_monogram_path() {
        let surface = ImageSurface::create(Format::ARgb32, 36, 36).expect("image surface");
        let context = Context::new(&surface).expect("Cairo context");
        context.move_to(18.0, 18.0);

        super::border_path(&context, 18.0, 18.0, 17.0);

        let first = context
            .copy_path()
            .expect("avatar border path")
            .iter()
            .next();
        assert_eq!(first, Some(PathSegment::MoveTo((35.0, 18.0))));
    }
}
