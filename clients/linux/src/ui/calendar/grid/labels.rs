//! A page's event labels, laid out once and drawn from what was kept (`docs/calendar.md` §7).
//!
//! Shaping text is what a frame of the drawn grid costs, and none of it changes while the grid
//! scrolls; only the wrapping changes with a resize. So each label is laid out once per page and
//! type size, its fixed widths are kept with it, and a title's wrapping is kept per width on
//! [`LABEL_STEP`](super::super::blocks::LABEL_STEP)'s grid and per line count. What is kept is the
//! render node, so a frame replays glyphs it already shaped.

use std::collections::HashMap;

use gtk::{cairo, gdk, pango, prelude::*};

use super::{
    glyphs::Glyphs,
    scene::{BandPaint, EventPaint},
};
use crate::ui::calendar::{
    blocks::{self, BAR_WIDTH, GLYPH_GAP, LABEL_PADDING},
    paint::{Rect, Rgb},
};

/// The all-day bar's type size.
const BAND_FONT_SIZE: f64 = 11.0;

/// One run of text, shaped and recorded.
pub(super) struct Text {
    node: Option<gtk::gsk::RenderNode>,
    pub(super) width: f64,
    pub(super) height: f64,
    /// Where each line ends, from the top: the height that keeps exactly that many whole lines.
    pub(super) line_bottoms: Vec<f64>,
}

impl Text {
    fn new(layout: &pango::Layout, color: &gdk::RGBA) -> Self {
        let (_, logical) = layout.pixel_extents();
        let snapshot = gtk::Snapshot::new();
        snapshot.append_layout(layout, color);
        let mut line_bottoms = Vec::new();
        let mut lines = layout.iter();
        loop {
            let (_, line) = lines.line_extents();
            line_bottoms.push(f64::from(line.y() + line.height()) / f64::from(pango::SCALE));
            if !lines.next_line() {
                break;
            }
        }
        Self {
            node: snapshot.to_node(),
            width: f64::from(logical.width()),
            height: f64::from(logical.height()),
            line_bottoms,
        }
    }

    /// The height of the first `lines` lines, or of all of them where there are fewer.
    pub(super) fn height_of(&self, lines: u32) -> f64 {
        let index = usize::try_from(lines).unwrap_or(usize::MAX).max(1) - 1;
        self.line_bottoms
            .get(index)
            .or_else(|| self.line_bottoms.last())
            .copied()
            .unwrap_or(self.height)
    }

    /// The most whole lines, at most `lines` and never fewer than one, that end within `room`:
    /// the pitch a block counts its lines in is nominal, and a typeface with taller lines must not
    /// push the last line, or the time beneath it, through the block's edge.
    pub(super) fn fitting_lines(&self, lines: u32, room: f64) -> u32 {
        let most = usize::try_from(lines).unwrap_or(usize::MAX).max(1);
        let fit = self
            .line_bottoms
            .iter()
            .take(most)
            .take_while(|bottom| **bottom <= room)
            .count()
            .max(1);
        u32::try_from(fit).unwrap_or(1)
    }

    /// The height of [`Self::fitting_lines`].
    #[cfg(test)]
    pub(super) fn fitting(&self, lines: u32, room: f64) -> f64 {
        self.height_of(self.fitting_lines(lines, room))
    }

    /// How many lines the text was laid out in.
    #[cfg(test)]
    pub(super) fn line_count(&self) -> u32 {
        u32::try_from(self.line_bottoms.len()).unwrap_or(u32::MAX)
    }

    fn draw(&self, context: &cairo::Context, x: f64, y: f64) {
        let Some(node) = &self.node else {
            return;
        };
        let _ = context.save();
        context.translate(x, y);
        node.draw(context);
        let _ = context.restore();
    }
}

/// One event's label at one type size.
pub(super) struct Label {
    layout: pango::Layout,
    color: gdk::RGBA,
    /// The height of one line of the title, which is where a whole line ends.
    pub(super) line: f64,
    time: Option<Text>,
    range: Option<Text>,
    /// The title by wrapping width and the most lines it may take, the last ending in an ellipsis
    /// where the title runs on.
    wrapped: HashMap<(i32, u32), Text>,
}

impl Label {
    pub(super) fn new(context: &pango::Context, title: &str, size: f64, color: Rgb) -> Self {
        let layout = pango::Layout::new(context);
        layout.set_font_description(Some(&font(context, size, pango::Weight::Semibold)));
        #[allow(clippy::cast_possible_truncation)]
        let color = gdk::RGBA::new(color.red as f32, color.green as f32, color.blue as f32, 1.0);
        layout.set_text(title);
        layout.set_wrap(pango::WrapMode::WordChar);
        layout.set_ellipsize(pango::EllipsizeMode::End);
        let line = f64::from(layout.pixel_extents().1.height());
        Self {
            line,
            layout,
            color,
            time: None,
            range: None,
            wrapped: HashMap::new(),
        }
    }

    fn with_time(mut self, context: &pango::Context, event: &EventPaint, size: f64) -> Self {
        let layout = pango::Layout::new(context);
        layout.set_font_description(Some(&font(context, size, pango::Weight::Normal)));
        layout.set_text(&event.time);
        self.time = Some(Text::new(&layout, &self.color));
        layout.set_text(&event.range);
        self.range = Some(Text::new(&layout, &self.color));
        self
    }

    /// The title wrapped to `width`, a multiple of the label step, over at most `lines` lines.
    ///
    /// By word, and inside a word only where the word alone is wider than the line, so a long
    /// word carries on to the next line rather than being cut at the block's edge. A title with
    /// more than `lines` lines ends its last one in an ellipsis (`docs/calendar.md` §4).
    pub(super) fn wrapped(&mut self, width: f64, lines: u32) -> &Text {
        let (layout, color) = (&self.layout, &self.color);
        self.wrapped
            .entry((blocks::wrap_key(width), lines.max(1)))
            .or_insert_with(|| {
                #[allow(clippy::cast_possible_truncation)]
                layout.set_width((width * f64::from(pango::SCALE)) as i32);
                layout.set_height(-i32::try_from(lines.max(1)).unwrap_or(i32::MAX));
                Text::new(layout, color)
            })
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Key {
    /// A timed event, by its place in the page, at a type size in tenths of a unit.
    Event(usize, u32),
    Band(usize),
}

/// The labels of one page, cleared when the page or the surface's typeface changes.
#[derive(Default)]
pub(super) struct Labels {
    held: HashMap<Key, Label>,
    /// The typeface the held labels were shaped in.
    font: Option<pango::FontDescription>,
}

impl Labels {
    pub(super) fn clear(&mut self) {
        self.held.clear();
    }

    /// Drops what was shaped in another typeface: a change of the interface font redraws the grid
    /// without changing its page.
    fn follow(&mut self, context: &pango::Context) {
        let font = context.font_description();
        if self.font != font {
            self.held.clear();
            self.font = font;
        }
    }

    /// How many labels have been laid out since the page last changed.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.held.len()
    }

    fn event(
        &mut self,
        context: &pango::Context,
        index: usize,
        event: &EventPaint,
        size: f64,
    ) -> &mut Label {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let key = Key::Event(index, (size * 10.0) as u32);
        self.held.entry(key).or_insert_with(|| {
            Label::new(context, &event.title, size, event.colors.text)
                .with_time(context, event, size)
        })
    }

    fn band(&mut self, context: &pango::Context, index: usize, band: &BandPaint) -> &mut Label {
        self.held
            .entry(Key::Band(index))
            .or_insert_with(|| Label::new(context, &band.title, BAND_FONT_SIZE, band.colors.text))
    }
}

/// What one paint draws its labels with: the surface's own text context, the page's labels and
/// its glyphs.
pub(super) struct Ink<'a> {
    pub(super) pango: pango::Context,
    pub(super) labels: &'a mut Labels,
    pub(super) glyphs: Glyphs,
}

impl<'a> Ink<'a> {
    pub(super) fn of(widget: &impl IsA<gtk::Widget>, labels: &'a mut Labels) -> Self {
        let pango = widget.pango_context();
        labels.follow(&pango);
        Self {
            pango,
            labels,
            glyphs: Glyphs::of(widget),
        }
    }
}

/// A timed block's label: the title wrapped over every whole line the block has room for, the
/// last ending in an ellipsis where the title runs on, the time beneath it, and the meeting and
/// repeat glyphs in the top-right corner. A block too short for one line draws none: a title cut
/// through the middle reads as a broken grid (§4).
pub(super) fn draw_event(
    context: &cairo::Context,
    ink: &mut Ink<'_>,
    index: usize,
    event: &EventPaint,
    rect: Rect,
    hour_height: f64,
) {
    let minutes = event.end_minutes.saturating_sub(event.start_minutes);
    let lines = blocks::title_lines(minutes, hour_height);
    if lines == 0 {
        return;
    }
    let size = blocks::font_size(minutes);
    let space = blocks::label_space(minutes, hour_height);
    let with_time = blocks::shows_time(minutes, hour_height);
    let top = rect.y + blocks::inset(minutes) - blocks::GAP;
    let left = rect.x + BAR_WIDTH + LABEL_PADDING;
    let width = (rect.x + rect.width - LABEL_PADDING - left).max(0.0);
    let glyphs = &ink.glyphs;
    let label = ink.labels.event(&ink.pango, index, event, size);
    let _ = context.save();
    context.rectangle(rect.x, rect.y, rect.width, rect.height);
    context.clip();

    // In the top-right corner, where Apple's Calendar keeps its own, so the title wraps beside
    // them; and only while the title keeps room of its own.
    let count = u32::from(event.has_conference) + u32::from(event.repeats);
    let glyphs_width = blocks::glyphs_width(count, size);
    let available = blocks::beside_glyphs(width, glyphs_width).map_or(width, |room| {
        let mut x = left + width - glyphs_width;
        let y = top + ((label.line - size) / 2.0).max(0.0);
        let color = event.colors.text;
        if event.has_conference {
            glyphs.camera.draw(context, x, y, size, color);
            x += size + GLYPH_GAP;
        }
        if event.repeats {
            glyphs.repeat.draw(context, x, y, size, color);
        }
        room
    });

    let wrap = blocks::wrap_width(available);
    let line = label.line;
    // Chosen before the title is fitted, so a time too wide to show gives its line to the title.
    let (time_line, time_height) = match (&label.time, &label.range) {
        (Some(time), Some(range)) if with_time => {
            match blocks::time_line(range.width, time.width, width) {
                blocks::TimeLine::Range => (blocks::TimeLine::Range, range.height),
                blocks::TimeLine::Start => (blocks::TimeLine::Start, time.height),
                blocks::TimeLine::Hidden => (blocks::TimeLine::Hidden, 0.0),
            }
        }
        _ => (blocks::TimeLine::Hidden, 0.0),
    };
    let lines = if with_time && time_line == blocks::TimeLine::Hidden {
        lines + 1
    } else {
        lines
    };
    // The lines that end inside the block, from the title laid out over all it may take; then the
    // title laid out over exactly those, so the last one drawn carries the ellipsis.
    let fit = label
        .wrapped(wrap, lines)
        .fitting_lines(lines, space - time_height);
    let text = label.wrapped(wrap, fit);
    let title_height = text.height_of(fit).max(line.min(text.height));
    clipped(
        context,
        Rect {
            x: left,
            y: top,
            width: available,
            height: title_height,
        },
        |context| {
            text.draw(context, left, top);
        },
    );

    // Only where it ends inside the block: a time cut through the middle reads as a broken grid.
    let shown = match time_line {
        blocks::TimeLine::Range => label.range.as_ref(),
        blocks::TimeLine::Start => label.time.as_ref(),
        blocks::TimeLine::Hidden => None,
    };
    if let Some(shown) = shown
        && title_height + time_height <= space
    {
        let height = shown.height;
        let y = top + title_height;
        clipped(
            context,
            Rect {
                x: left,
                y,
                width,
                height,
            },
            |context| {
                shown.draw(context, left, y);
            },
        );
    }
    let _ = context.restore();
}

/// An all-day bar's title on one line, and the camera after it for an event with a video meeting.
/// The title gives up the camera's room first, so the camera stays in sight; a bar too narrow for
/// both draws the title alone, and its spoken label still says "video meeting".
pub(super) fn draw_band(
    context: &cairo::Context,
    ink: &mut Ink<'_>,
    index: usize,
    band: &BandPaint,
    rect: Rect,
) {
    let glyphs = &ink.glyphs;
    let label = ink.labels.band(&ink.pango, index, band);
    let left = rect.x + BAR_WIDTH + LABEL_PADDING;
    let room = (rect.x + rect.width - LABEL_PADDING - left).max(0.0);
    let size = BAND_FONT_SIZE;
    let reserve = size + GLYPH_GAP;
    let camera = band.has_conference && room - reserve >= blocks::MINIMUM_TITLE_WIDTH;
    let title_room = if camera { room - reserve } else { room };
    let top = rect.y + ((rect.height - label.line) / 2.0).max(0.0);
    let text = label.wrapped(blocks::wrap_width(title_room), 1);
    clipped(
        context,
        Rect {
            x: left,
            y: rect.y,
            width: title_room,
            height: rect.height,
        },
        |context| text.draw(context, left, top),
    );
    if camera {
        let x = left + text.width.min(title_room) + GLYPH_GAP;
        let y = top + ((label.line - size) / 2.0).max(0.0);
        glyphs.camera.draw(context, x, y, size, band.colors.text);
    }
}

fn clipped(context: &cairo::Context, rect: Rect, draw: impl FnOnce(&cairo::Context)) {
    let _ = context.save();
    context.rectangle(rect.x, rect.y, rect.width.max(0.0), rect.height.max(0.0));
    context.clip();
    draw(context);
    let _ = context.restore();
}

/// The surface's own typeface at `size` units and `weight`.
fn font(context: &pango::Context, size: f64, weight: pango::Weight) -> pango::FontDescription {
    let mut font = context.font_description().unwrap_or_default();
    font.set_weight(weight);
    font.set_absolute_size(size * f64::from(pango::SCALE));
    font
}
