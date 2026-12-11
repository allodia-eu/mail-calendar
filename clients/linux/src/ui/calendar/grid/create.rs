//! Drag-to-create interaction over the immutable grid scene.

use super::scene::{GUTTER, GridScene};
use crate::ui::calendar::drag::{CreateDrag, CreateSlot, DragMetrics};

impl GridScene {
    pub(super) const fn drag(&self) -> Option<CreateDrag> {
        self.drag
    }

    pub(super) fn begin_create(&mut self, x: f64, y: f64, width: f64) -> bool {
        if !self.is_materialized || self.create.is_none() {
            return false;
        }
        let geometry = self.geometry(width);
        if geometry.hits.iter().any(|hit| hit.contains(x, y)) {
            return false;
        }
        let Some((day, raw_minute)) = self.drag_metrics(width).point(x, y) else {
            return false;
        };
        let Some(date) = self.days.get(day).map(|value| value.date) else {
            return false;
        };
        self.drag = Some(CreateDrag::begin(date, day, raw_minute));
        self.held = false;
        true
    }

    pub(super) fn update_create(&mut self, y: f64, width: f64) {
        let Some(drag) = self.drag else {
            return;
        };
        if let Some(raw_minute) = self.drag_metrics(width).clamped_minute(y) {
            self.drag = Some(drag.moved_to(raw_minute));
        }
    }

    /// The slot the drag drew. It stays drawn, settled on the grid's steps, until
    /// [`Self::release_held`].
    pub(super) fn finish_create(&mut self) -> Option<CreateSlot> {
        let slot = self.drag.map(CreateDrag::slot);
        self.held = slot.is_some();
        slot
    }

    pub(super) fn cancel_create(&mut self) {
        self.drag = None;
        self.held = false;
    }

    /// Lets go of a finished slot; whether there was one to redraw without.
    pub(super) fn release_held(&mut self) -> bool {
        if !self.held {
            return false;
        }
        self.cancel_create();
        true
    }

    /// Where the finished slot is drawn, in the hours' coordinates.
    pub(super) fn held_rect(&self, width: f64) -> Option<super::super::paint::Rect> {
        let drag = self.drag.filter(|_| self.held)?;
        let preview = drag.preview();
        let day_width = self.geometry(width).day_width;
        Some(super::super::paint::Rect {
            x: GUTTER + super::scene::pixels(preview.day) * day_width,
            y: f64::from(preview.start_minutes) * self.hour_height / 60.0,
            width: day_width,
            height: f64::from(preview.minutes()) * self.hour_height / 60.0,
        })
    }

    fn drag_metrics(&self, width: f64) -> DragMetrics {
        DragMetrics {
            gutter: GUTTER,
            content_top: 0.0,
            day_width: self.geometry(width).day_width,
            hour_height: self.hour_height,
            days: self.days.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use time::{Date, Month};

    use super::GridScene;
    use crate::ui::calendar::{
        EventIdentity,
        grid::scene::{CreatePaint, DayPaint, EventPaint},
        paint::Rgb,
    };

    fn date() -> Date {
        Date::from_calendar_date(2026, Month::July, 22).unwrap()
    }

    fn scene() -> GridScene {
        let mut scene = GridScene::empty();
        scene.days = vec![DayPaint {
            date: date(),
            label: "Wed 22".to_owned(),
            is_today: false,
        }];
        scene.hour_height = 60.0;
        scene.is_materialized = true;
        scene.create = Some(CreatePaint {
            background: Rgb::new(0.2, 0.3, 0.4),
            border: Rgb::new(0.1, 0.2, 0.3),
        });
        scene
    }

    #[test]
    fn a_settled_grid_drag_names_the_date_and_snapped_range_it_drew() {
        let mut scene = scene();
        assert!(scene.begin_create(80.0, 10.0 * 60.0 + 5.0, 168.0));
        scene.update_create(11.0 * 60.0 + 28.0, 168.0);
        let slot = scene.finish_create().unwrap();
        assert!(scene.release_held());
        assert_eq!(slot.date, date());
        assert_eq!(slot.start_minutes, 10 * 60);
        assert_eq!(slot.end_minutes, 11 * 60 + 30);
    }

    #[test]
    fn a_finished_slot_stays_held_until_it_is_released() {
        let mut scene = scene();
        assert!(scene.begin_create(80.0, 10.0 * 60.0 + 5.0, 168.0));
        scene.update_create(11.0 * 60.0 + 28.0, 168.0);
        scene.finish_create().unwrap();
        assert!(scene.held_rect(168.0).is_some());
        assert!(scene.release_held());
        assert!(scene.held_rect(168.0).is_none());
        assert!(!scene.release_held(), "nothing is left to let go of");
    }

    #[test]
    fn an_event_keeps_its_click_instead_of_starting_a_create_drag() {
        let mut scene = scene();
        scene.events.push(EventPaint {
            identity: EventIdentity {
                account: "account".to_owned(),
                key: "event".to_owned(),
                occurrence: String::new(),
            },
            title: "Planning".to_owned(),
            spoken: "Planning, 10:00–11:00, Work".to_owned(),
            has_conference: false,
            day: 0,
            start_minutes: 10 * 60,
            end_minutes: 11 * 60,
            column: 0,
            columns: 1,
            colors: crate::ui::calendar::paint::event_colors("#2f6fa8", false),
            awaiting: false,
            repeats: false,
            time: "10:00".to_owned(),
            range: "10:00–11:00".to_owned(),
        });
        assert!(!scene.begin_create(80.0, 10.5 * 60.0, 168.0));
        assert!(scene.drag().is_none());
    }
}
