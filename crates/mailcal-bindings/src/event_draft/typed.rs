//! A time typed into a start or end field, read the same way on every platform.

/// The minutes since midnight `text` names, or `None` where it names no time of day.
///
/// Read: `9`, `09`, `930`, `0930`, `9:30`, `9.30`, `9h30` and `21:15`, each optionally followed by
/// `am` or `pm` (`a`, `p`, with or without dots and a space), which take hours 1 to 12. Nothing is
/// rounded: `11:15` is 675. A client sends the answer as `StartTime` or `EndTime` and the view
/// reports an end before the start, as for a pick.
#[must_use]
#[uniffi::export]
pub fn event_time_parse(text: String) -> Option<u32> {
    let lower = text.trim().to_lowercase().replace('.', ":");
    let (clock, half) = split_half(lower.trim_end_matches(':').trim());
    let (hour, minute) = clock_parts(clock.trim())?;
    let hour = match half {
        None if hour < 24 => hour,
        Some(pm) if (1..=12).contains(&hour) => hour % 12 + if pm { 12 } else { 0 },
        _ => return None,
    };
    (minute < 60).then_some(hour * 60 + minute)
}

/// The clock and whether a trailing marker says afternoon (`Some(true)`) or morning.
fn split_half(text: &str) -> (&str, Option<bool>) {
    for (marker, pm) in [("am", false), ("pm", true), ("a:m", false), ("p:m", true)] {
        if let Some(clock) = text.strip_suffix(marker) {
            return (clock, Some(pm));
        }
    }
    for (marker, pm) in [('a', false), ('p', true)] {
        if let Some(clock) = text.strip_suffix(marker) {
            return (clock, Some(pm));
        }
    }
    (text, None)
}

fn clock_parts(clock: &str) -> Option<(u32, u32)> {
    if let Some((hour, minute)) = clock.split_once([':', 'h']) {
        let minute = if minute.is_empty() { "00" } else { minute };
        return Some((digits(hour, 1..=2)?, digits(minute, 2..=2)?));
    }
    match clock.len() {
        1 | 2 => Some((digits(clock, 1..=2)?, 0)),
        3 | 4 => {
            // `None` where the cut falls inside a character, which is no digit either.
            let (hour, minute) = clock.split_at_checked(clock.len() - 2)?;
            Some((digits(hour, 1..=2)?, digits(minute, 2..=2)?))
        }
        _ => None,
    }
}

fn digits(text: &str, length: std::ops::RangeInclusive<usize>) -> Option<u32> {
    (length.contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::event_time_parse;

    fn parse(text: &str) -> Option<u32> {
        event_time_parse(text.to_owned())
    }

    #[test]
    fn a_clock_is_read_in_its_usual_spellings() {
        for text in ["11:15", "11.15", "11h15", "1115", " 11:15 "] {
            assert_eq!(parse(text), Some(11 * 60 + 15), "{text}");
        }
        assert_eq!(parse("9"), Some(9 * 60));
        assert_eq!(parse("930"), Some(9 * 60 + 30));
        assert_eq!(parse("0:00"), Some(0));
        assert_eq!(parse("23:59"), Some(23 * 60 + 59));
        assert_eq!(parse("9h"), Some(9 * 60));
    }

    #[test]
    fn am_and_pm_take_twelve_hours() {
        assert_eq!(parse("9pm"), Some(21 * 60));
        assert_eq!(parse("9:30 PM"), Some(21 * 60 + 30));
        assert_eq!(parse("12am"), Some(0));
        assert_eq!(parse("12 p.m."), Some(12 * 60));
        assert_eq!(parse("7a"), Some(7 * 60));
        assert_eq!(parse("13pm"), None);
        assert_eq!(parse("0am"), None);
    }

    #[test]
    fn what_names_no_time_is_refused() {
        for text in ["", "24:00", "9:60", "9:5", "12345", "noon", "9:30:00", "-1"] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_letter_of_several_bytes_names_no_time() {
        for text in ["é1", "1é", "1é1", "é11", "11é", "١٢", "é", "9:é", "1é1 pm"] {
            assert_eq!(parse(text), None, "{text}");
        }
    }
}
