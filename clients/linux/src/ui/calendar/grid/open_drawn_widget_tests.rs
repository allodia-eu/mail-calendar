use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;

use super::super::{
    GridSurface,
    scene::{DayPaint, EventPaint, GridScene},
};
use crate::ui::{
    AppInput,
    calendar::{EventIdentity, anchor, paint::event_colors},
};

fn design_sync() -> EventIdentity {
    EventIdentity {
        account: "alice@test.local".to_owned(),
        key: "design-sync".to_owned(),
        occurrence: String::new(),
    }
}

/// A day with one event in the evening, out of view of a grid framed on any morning.
fn evening_scene() -> GridScene {
    let mut scene = GridScene::empty();
    scene.days = vec![DayPaint {
        date: time::Date::from_calendar_date(2026, time::Month::December, 7).unwrap(),
        label: "Mon 7".to_owned(),
        is_today: false,
    }];
    scene.events = vec![EventPaint {
        identity: design_sync(),
        title: "Design sync".to_owned(),
        spoken: "Design sync, 22:00-22:45, Work".to_owned(),
        has_conference: true,
        day: 0,
        start_minutes: 22 * 60,
        end_minutes: 22 * 60 + 45,
        column: 0,
        columns: 1,
        colors: event_colors("#2f6fa8", false),
        awaiting: false,
        repeats: false,
        time: "22:00".to_owned(),
        range: "22:00–22:45".to_owned(),
    }];
    scene.hidden_per_day = vec![0];
    scene.hour_height = 60.0;
    scene.visible_hours = 8;
    scene.timezone = "UTC".to_owned();
    scene.is_materialized = true;
    scene
}

/// An event opened with no click opens as a click on its block would: the hours scrolled so the
/// block is in view, the peek pointed at the block, then the open itself.
///
/// Without this the peek pointed at the middle of the calendar's surfaces, which before they are
/// laid out is their top left corner: the meeting screenshot showed the peek there, away from the
/// event it describes.
pub(crate) fn an_event_opened_without_a_click_opens_beside_its_block() {
    let (sender, receiver) = relm4::channel::<AppInput>();
    let opened = Rc::new(RefCell::new(None));
    {
        let opened = Rc::clone(&opened);
        gtk::glib::MainContext::default().spawn_local(async move {
            *opened.borrow_mut() = receiver.recv().await;
        });
    }
    let surface = GridSurface::new(sender);
    *surface.scene.borrow_mut() = evening_scene();
    let window = gtk::Window::new();
    window.set_default_size(900, 400);
    window.set_child(Some(&surface.root));
    window.present();
    surface.opened();

    surface.open_when_drawn(Some(&design_sync()));
    settle(|| opened.borrow().is_some());

    let Some(AppInput::OpenCalendarEvent(event)) = opened.borrow_mut().take() else {
        window.close();
        panic!("the event was never opened");
    };
    let adjustment = surface.scroller.vadjustment();
    let (top, bottom) = (
        adjustment.value(),
        adjustment.value() + adjustment.page_size(),
    );
    let (_, rect) = anchor::take(surface.root.upcast_ref());
    let hour_height = surface.scene.borrow().hour_height;
    let host_top = surface
        .hits
        .compute_point(&surface.root, &gtk::graphene::Point::new(0.0, 0.0))
        .expect("the hit plane is inside the grid")
        .y();
    window.close();

    assert_eq!(event, design_sync());
    let (start, end) = (22.0 * hour_height, (22.0 + 0.75) * hour_height);
    assert!(
        top <= start && end <= bottom,
        "the block at {start}..{end} was not scrolled into view: the hours show {top}..{bottom}"
    );
    let pointed = f64::from(rect.y()) - f64::from(host_top);
    assert!(
        (pointed - start).abs() < 2.0 && rect.height() > 1,
        "the peek points at {pointed} (height {}), not at the block at {start}",
        rect.height()
    );
}

fn settle(ready: impl Fn() -> bool) {
    let context = gtk::glib::MainContext::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while std::time::Instant::now() < deadline {
        while context.iteration(false) {}
        if ready() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}
