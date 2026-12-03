//! Dates in the app's language, from ICU4X's CLDR data.
//!
//! GLib formats only in the process locale, which the app's language choice does not change, so a
//! Dutch app on an English desktop wrote English months. These follow the language the strings
//! resolved to, in its formatting tag (`en-GB`, `pt-PT`; `docs/timestamps.md`).

use std::sync::OnceLock;

use icu_calendar::Gregorian;
use icu_datetime::{
    DateTimeFormatterPreferences, FixedCalendarDateTimeFormatter, fieldsets,
    input::Date,
    pattern::{DateTimePattern, FixedCalendarDateTimeNames, MonthNameLength, WeekdayNameLength},
};
use icu_locale_core::Locale;
use writeable::TryWriteable;

use crate::l10n;

/// What a date is written as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    /// "Thursday".
    Weekday,
    /// "Thu".
    WeekdayShort,
    /// "December", the standalone form a sentence names a month in.
    Month,
    /// "Dec".
    MonthShort,
    /// "2026".
    Year,
    /// "December 2026".
    MonthYear,
    /// "03/12/2026".
    Short,
    /// "Thu, 3 Dec 2026": what a date button says.
    Medium,
    /// "Thursday, 3 December 2026": the line a person reads before agreeing to a meeting.
    Long,
}

/// `date` in the app's language, or `None` for a date the Gregorian calendar cannot hold.
pub(super) fn format(date: time::Date, shape: Shape) -> Option<String> {
    format_in(formatting_locale(), date, shape)
}

fn formatting_locale() -> &'static Locale {
    static LOCALE: OnceLock<Locale> = OnceLock::new();
    LOCALE.get_or_init(|| {
        l10n::formatting_tag(l10n::active_locale())
            .parse()
            .unwrap_or(Locale::UNKNOWN)
    })
}

pub(super) fn format_in(locale: &Locale, date: time::Date, shape: Shape) -> Option<String> {
    let day = Date::try_new_gregorian(date.year(), u8::from(date.month()), date.day()).ok()?;
    let prefs = DateTimeFormatterPreferences::from(locale);
    if shape == Shape::Long
        && let Some(pattern) = long_pattern(locale)
    {
        return patterned(prefs, pattern, day);
    }
    macro_rules! with {
        ($set:expr) => {
            FixedCalendarDateTimeFormatter::<Gregorian, _>::try_new(prefs, $set)
                .ok()
                .map(|formatter| formatter.format(&day).to_string())
        };
    }
    match shape {
        Shape::Weekday => with!(fieldsets::E::long()),
        Shape::WeekdayShort => with!(fieldsets::E::medium()),
        Shape::Month => with!(fieldsets::M::long()),
        Shape::MonthShort => with!(fieldsets::M::medium()),
        Shape::Year => with!(fieldsets::Y::medium()),
        Shape::MonthYear => with!(fieldsets::YM::long()),
        Shape::Short => with!(fieldsets::YMD::short()),
        Shape::Medium => with!(fieldsets::YMDE::medium()),
        Shape::Long => with!(fieldsets::YMDE::long()),
    }
}

/// The long date's pattern where ICU4X's field-set data departs from what the other clients'
/// platforms write: for European Portuguese it picks a numeric date (`quinta-feira, 3/12/2026`),
/// where CLDR's full date style spells the month out.
fn long_pattern(locale: &Locale) -> Option<&'static str> {
    (locale.id.language.as_str() == "pt").then_some("EEEE, d 'de' MMMM 'de' y")
}

fn patterned(
    prefs: DateTimeFormatterPreferences,
    pattern: &str,
    day: Date<Gregorian>,
) -> Option<String> {
    let pattern = DateTimePattern::try_from_pattern_str(pattern).ok()?;
    let mut names =
        FixedCalendarDateTimeNames::<Gregorian, fieldsets::YMDE>::try_new(prefs).ok()?;
    names
        .include_month_names(MonthNameLength::Wide)
        .ok()?
        .include_weekday_names(WeekdayNameLength::Wide)
        .ok()?
        .include_decimal_formatter()
        .ok()?;
    names
        .with_pattern_unchecked(&pattern)
        .format(&day)
        .try_write_to_string()
        .ok()
        .map(std::borrow::Cow::into_owned)
}

#[cfg(test)]
mod tests {
    use time::{Date, Month};

    use super::{Shape, format_in};

    fn in_tag(tag: &str, shape: Shape) -> String {
        let date = Date::from_calendar_date(2026, Month::December, 3).unwrap();
        format_in(&tag.parse().unwrap(), date, shape).unwrap()
    }

    #[test]
    fn english_reads_in_british_order() {
        let tag = crate::l10n::formatting_tag("en");
        assert_eq!(in_tag(tag, Shape::Long), "Thursday, 3 December 2026");
        assert_eq!(in_tag(tag, Shape::Medium), "Thu, 3 Dec 2026");
        assert_eq!(in_tag(tag, Shape::Short), "03/12/2026");
        assert_eq!(in_tag(tag, Shape::MonthYear), "December 2026");
    }

    #[test]
    fn each_language_writes_its_own_words() {
        assert_eq!(in_tag("nl", Shape::Long), "donderdag 3 december 2026");
        assert_eq!(in_tag("de", Shape::Long), "Donnerstag, 3. Dezember 2026");
        assert_eq!(in_tag("fr", Shape::Weekday), "jeudi");
        assert_eq!(in_tag("es", Shape::MonthYear), "diciembre de 2026");
        assert_eq!(in_tag("it", Shape::MonthShort), "dic");
    }

    #[test]
    fn european_portuguese_spells_the_month_out() {
        let tag = crate::l10n::formatting_tag("pt");
        assert_eq!(tag, "pt-PT");
        assert_eq!(
            in_tag(tag, Shape::Long),
            "quinta-feira, 3 de dezembro de 2026"
        );
        assert_eq!(in_tag(tag, Shape::Month), "dezembro");
    }
}
