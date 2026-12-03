//! The grid's labels against the real text stack: wrapped by word, a word wider than the block
//! broken onto the next line, and laid out once per page however often the page is drawn
//! (`docs/calendar.md` §4 and §7).

use adw::prelude::*;

use super::{
    GridSurface,
    labels::Label,
    scene::{DayPaint, EventPaint, GridScene},
};
use crate::ui::{
    AppInput,
    calendar::{
        EventIdentity,
        blocks::{self, LABEL_STEP},
        paint::{Rgb, event_colors},
    },
};

pub(crate) fn a_title_wraps_by_word_and_a_word_wider_than_the_block_breaks() {
    let widget = gtk::Label::new(None);
    let context = widget.pango_context();
    let black = Rgb::new(0.0, 0.0, 0.0);

    let mut label = Label::new(&context, "Quarterly planning review", 11.0, black);
    let line = label.line;
    let wrap = blocks::wrap_width(width_of(&context, "Quarterly") + LABEL_STEP);
    let text = label.wrapped(wrap, 99);
    // More than one line, none wider than the room it was wrapped to.
    let lines = text.line_bottoms.len();
    assert!(lines >= 2, "{lines} lines");
    assert!(text.width <= wrap, "{} wider than {wrap}", text.width);
    // Cut after a whole line, at the first line's own height, and never taller than the text.
    assert!((text.height_of(1) - line).abs() < 1.0);
    assert!(text.height_of(1) < text.height_of(2));
    assert!((text.height_of(99) - text.height).abs() < 1.0);
    // A typeface taller than the pitch the block counted in keeps only the lines that end inside
    // it, and never fewer than one.
    let two = text.height_of(2);
    assert!((text.fitting(99, two) - two).abs() < f64::EPSILON);
    assert!((text.fitting(99, two - 0.5) - text.height_of(1)).abs() < f64::EPSILON);
    assert!((text.fitting(99, 0.0) - text.height_of(1)).abs() < f64::EPSILON);
    // Held to one line, the title ends in an ellipsis rather than running out of the block.
    let one = label.wrapped(wrap, 1);
    assert_eq!(one.line_count(), 1);
    assert!(one.width <= wrap, "{} wider than {wrap}", one.width);

    // A word wider than the block carries on to the next line instead of being cut at its edge.
    let mut long = Label::new(&context, "Partnership", 11.0, black);
    let narrow = blocks::wrap_width(width_of(&context, "Partnership") / 2.0);
    let broken = long.wrapped(narrow, 99);
    assert!(broken.line_count() >= 2, "{} lines", broken.line_count());
    assert!(
        broken.width <= narrow,
        "{} wider than {narrow}",
        broken.width
    );
}

/// The width `text` takes on one line in the grid's title face.
fn width_of(context: &gtk::pango::Context, text: &str) -> f64 {
    let mut label = Label::new(context, text, 11.0, Rgb::new(0.0, 0.0, 0.0));
    label.wrapped(10_000.0, 1).width
}

pub(crate) fn a_label_is_laid_out_once_per_page_however_often_it_is_drawn() {
    let (sender, _receiver) = relm4::channel::<AppInput>();
    let surface = GridSurface::new(sender);
    let mut scene = GridScene::empty();
    scene.days = vec![DayPaint {
        date: time::Date::from_calendar_date(2026, time::Month::August, 27).unwrap(),
        label: "Thu 27".to_owned(),
        is_today: false,
    }];
    scene.events = vec![
        event("standup", "Daily standup", 0, 9 * 60, false),
        event("review", "Quarterly planning review", 0, 10 * 60, true),
    ];
    scene.hidden_per_day = vec![0];
    scene.visible_hours = 24;
    scene.is_materialized = true;
    scene.timezone = "UTC".to_owned();
    *surface.scene.borrow_mut() = scene;
    let window = gtk::Window::new();
    window.set_default_size(600, 1600);
    window.set_child(Some(&surface.root));
    window.present();
    settle(|| surface.labels.borrow().len() == 2);
    assert_eq!(surface.labels.borrow().len(), 2);

    for _ in 0..3 {
        surface.drawing.queue_draw();
        settle(|| false);
    }
    assert_eq!(surface.labels.borrow().len(), 2);
    window.destroy();
}

/// A period still loading is drawn as any other, its events included, under the pill
/// (`docs/calendar.md`, "Showing a period that is loading"). The surface used to paint words in
/// place of the grid, so it laid out no label at all.
pub(crate) fn a_page_still_loading_draws_its_grid_and_events() {
    let (sender, _receiver) = relm4::channel::<AppInput>();
    let surface = GridSurface::new(sender);
    let mut scene = GridScene::empty();
    scene.days = vec![DayPaint {
        date: time::Date::from_calendar_date(2026, time::Month::August, 27).unwrap(),
        label: "Thu 27".to_owned(),
        is_today: false,
    }];
    scene.events = vec![event("standup", "Daily standup", 0, 9 * 60, false)];
    scene.hidden_per_day = vec![0];
    scene.visible_hours = 24;
    scene.is_materialized = false;
    scene.timezone = "UTC".to_owned();
    *surface.scene.borrow_mut() = scene;
    let window = gtk::Window::new();
    window.set_default_size(600, 1600);
    window.set_child(Some(&surface.root));
    window.present();
    settle(|| surface.labels.borrow().len() == 1);
    assert_eq!(
        surface.labels.borrow().len(),
        1,
        "a page still loading drew no event: the grid was replaced by words"
    );
    window.destroy();
}

fn event(key: &str, title: &str, day: usize, start: u32, awaiting: bool) -> EventPaint {
    EventPaint {
        identity: EventIdentity {
            account: "alice@test.local".to_owned(),
            key: key.to_owned(),
            occurrence: String::new(),
        },
        title: title.to_owned(),
        spoken: title.to_owned(),
        has_conference: true,
        day,
        start_minutes: start,
        end_minutes: start + 60,
        column: 0,
        columns: 1,
        colors: event_colors("#2f6fa8", false),
        awaiting,
        repeats: true,
        time: "09:00".to_owned(),
        range: "09:00–10:00".to_owned(),
    }
}

fn settle(ready: impl Fn() -> bool) {
    let context = gtk::glib::MainContext::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
    while std::time::Instant::now() < deadline {
        while context.iteration(false) {}
        if ready() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}
