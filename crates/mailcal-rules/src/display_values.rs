//! The display preferences' values and bounds, which every host shares and stores its own way:
//! which day a week starts on, the 12/24-hour clock, whether the app paints light or dark, and how
//! much of the day the calendar shows at once.
//!
//! The clock and calendar defaults here are European by design (Monday, 24-hour) and
//! deliberately **not** derived from the device locale: a locale default is invisible and
//! unoverridable. [`Appearance`] is the exception that proves it: the host's light/dark setting is
//! visible and overridable, so following it is a real default rather than a hidden one.

/// Which day a calendar week begins on, as a persisted app-level preference.
///
/// **Defaults to Monday**: the ISO-8601 week, and the convention across Europe, where this
/// product's users are. It is deliberately *not* derived from the device locale: a locale default
/// is invisible and unoverridable, so a user whose phone is set to `en-US` would silently get a
/// Sunday-start week with no way to say otherwise.
///
/// This is not cosmetic. Get it wrong and every column of the grid shifts, so the user reads
/// Tuesday's meetings under Monday's heading.
///
/// Saturday-start weeks (much of the Middle East) are a real convention this does not yet cover;
/// see `docs/calendar.md`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum WeekStart {
    /// The week begins on Monday; ISO-8601, and the European convention. The default.
    #[default]
    Monday,
    /// The week begins on Sunday: the convention in the US and much of Asia.
    Sunday,
}

impl WeekStart {
    /// Whether the week begins on Monday: the form the grid's day-axis maths takes.
    #[must_use]
    pub fn starts_monday(self) -> bool {
        matches!(self, Self::Monday)
    }
}

/// Whether times are shown on a 24-hour or a 12-hour clock, as a persisted app-level preference.
///
/// **Defaults to 24-hour**: the European convention. It spans **mail and calendar alike**: a
/// message list that reads `14:05` beside a calendar that reads `2 PM` is one app disagreeing with
/// itself, which is exactly what happened before this setting existed (the mail list hard-coded
/// 24-hour while the calendar read the device's own clock setting).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum TimeFormat {
    /// `14:05`. The default.
    #[default]
    TwentyFourHour,
    /// `2:05 PM`.
    TwelveHour,
}

impl TimeFormat {
    /// Whether times render on a 24-hour clock.
    #[must_use]
    pub fn is_24_hour(self) -> bool {
        matches!(self, Self::TwentyFourHour)
    }
}

/// Whether the app paints itself light or dark, as a persisted app-level preference.
///
/// **Defaults to [`Appearance::System`]**: the host's own light/dark setting, followed while the
/// app runs, which is what every client did before this preference existed. The other two are an
/// explicit override for a user who wants their mail in the scheme their desktop is not set to.
///
/// Unlike [`WeekStart`] and [`TimeFormat`] this changes nothing the core computes: the calendar
/// already emits both halves of every swatch and the client picks one. It lives here so the choice
/// survives a restart and so four clients cannot each invent their own default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Appearance {
    /// Follow the host's light/dark setting, including while the app is running. The default.
    #[default]
    System,
    /// Light, whatever the host is set to.
    Light,
    /// Dark, whatever the host is set to.
    Dark,
}

/// Which shape the calendar opens in: the last one the user was looking at.
///
/// A persisted **core** setting rather than client state, for the same reason as [`WeekStart`]: it
/// is the user's choice, and it must survive the app being closed. It also has to survive being
/// *read* by more than one client, and a client-local default is how the macOS app and the phone
/// end up disagreeing about what "the calendar" looks like.
///
/// Until the user chooses a shape, the device decides (`CalendarLayout::default_for`): three days
/// on a phone, the whole week elsewhere.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum CalendarLayout {
    /// One day at a time.
    Day,
    /// Three days.
    ThreeDay,
    /// Monday to Friday.
    WorkWeek,
    /// The whole week. The default everywhere but a phone (`CalendarLayout::default_for`).
    #[default]
    Week,
    /// The month grid: a different layout, not a zoom level.
    Month,
    /// The agenda list; likewise.
    Agenda,
}

impl CalendarLayout {
    /// The shape a calendar opens in before the user has chosen one: three days on a phone, whose
    /// width gives seven columns too little room to read a title in, and the whole week everywhere
    /// else. A product decision (`docs/calendar.md` §8).
    #[must_use]
    pub const fn default_for(phone: bool) -> Self {
        if phone { Self::ThreeDay } else { Self::Week }
    }
}

/// The narrowest calendar horizon the grid will zoom to; below this an event's label cannot fit
/// inside its own block, and the grid becomes a wall of unreadable colour.
pub const MIN_VISIBLE_HOURS: u8 = 4;

/// The widest horizon: the whole day at once.
pub const MAX_VISIBLE_HOURS: u8 = 24;

/// The default horizon: how many hours of the day the calendar grid shows at once before the user
/// pinches. A working day's worth, which is what a calendar is usually opened to look at.
pub const DEFAULT_VISIBLE_HOURS: u8 = 12;

/// Clamps a requested calendar horizon into [`MIN_VISIBLE_HOURS`]..=[`MAX_VISIBLE_HOURS`].
///
/// Validation lives here rather than in each client so a pinch that runs off the end of its gesture
/// cannot leave one client showing a 1-hour day and another a 40-hour one.
#[must_use]
pub fn clamp_visible_hours(hours: u8) -> u8 {
    hours.clamp(MIN_VISIBLE_HOURS, MAX_VISIBLE_HOURS)
}

/// The horizons Settings offers, in hours. A pinch can leave the grid between two of them.
const VISIBLE_HOURS_STOPS: [u8; 5] = [6, 8, 12, 16, 24];

/// What Settings offers for the calendar's horizon, narrowest first: the stops, and `current` among
/// them where a pinch left it between two, so the choice on screen is always the one the grid
/// shows.
#[must_use]
pub fn visible_hours_choices(current: u8) -> Vec<u8> {
    let current = clamp_visible_hours(current);
    let mut choices = VISIBLE_HOURS_STOPS.to_vec();
    if let Err(at) = choices.binary_search(&current) {
        choices.insert(at, current);
    }
    choices
}

#[cfg(test)]
mod tests {
    use super::{MAX_VISIBLE_HOURS, MIN_VISIBLE_HOURS, clamp_visible_hours, visible_hours_choices};

    #[test]
    fn a_horizon_is_clamped_to_the_hours_the_grid_can_draw() {
        assert_eq!(clamp_visible_hours(0), MIN_VISIBLE_HOURS);
        assert_eq!(clamp_visible_hours(9), 9);
        assert_eq!(clamp_visible_hours(40), MAX_VISIBLE_HOURS);
    }

    /// The names a host stores, which a store written by another host must read.
    #[cfg(feature = "serde")]
    #[test]
    fn each_value_is_stored_by_its_snake_case_name() {
        use super::{Appearance, CalendarLayout, TimeFormat, WeekStart};
        let stored = serde_json::json!([
            WeekStart::Sunday,
            TimeFormat::TwentyFourHour,
            Appearance::Dark,
            CalendarLayout::ThreeDay,
        ]);
        assert_eq!(
            stored,
            serde_json::json!(["sunday", "twenty_four_hour", "dark", "three_day"])
        );
    }

    #[test]
    fn settings_offers_the_stops_and_a_horizon_a_pinch_left_between_them() {
        assert_eq!(visible_hours_choices(12), [6, 8, 12, 16, 24]);
        assert_eq!(visible_hours_choices(9), [6, 8, 9, 12, 16, 24]);
        assert_eq!(visible_hours_choices(1), [4, 6, 8, 12, 16, 24]);
    }
}
