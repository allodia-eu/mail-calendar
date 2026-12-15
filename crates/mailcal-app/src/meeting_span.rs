//! When a meeting made at a service for an event starts and ends (`docs/conferencing.md` rule
//! 15): from the event's start to the end of its last occurrence, since a service that expires a
//! meeting does so after its end.

use engine_api::{CalendarDateTime, Duration, Provider, Recurrence, UtcDateTime, series_end};

use crate::App;

/// How long a meeting made for a series that never ends lasts at its service: as long as a
/// service keeps a meeting with a fixed end, and long enough that Zoom makes it a meeting with
/// no fixed time.
const OPEN_SERIES: core::time::Duration = core::time::Duration::from_hours(365 * 24);

impl<P: Provider> App<P> {
    /// The start and end of the meeting for an event starting at `start`, whose first occurrence
    /// lasts `first` and which repeats as `recurrence` says.
    ///
    /// # Errors
    ///
    /// The times cannot be placed. A series the engine cannot expand is treated as one that never
    /// ends.
    pub(crate) fn meeting_span(
        &self,
        start: &CalendarDateTime,
        first: Duration,
        recurrence: Option<&Recurrence>,
    ) -> Result<(UtcDateTime, UtcDateTime), String> {
        let from = self.instant(start)?;
        let Some(recurrence) = recurrence.filter(|recurrence| !recurrence.rules.is_empty()) else {
            let end = start.checked_add(first).map_err(|err| err.to_string())?;
            return Ok((from, self.instant(&end)?));
        };
        let last =
            series_end(start, first, Some(recurrence), &self.active_zone()).unwrap_or_else(|err| {
                // A meeting that outlasts the series is harmless; one refused for it is not.
                log::info!(
                    "a series' last occurrence could not be found ({err}); its meeting is kept open"
                );
                None
            });
        let end = match last {
            Some(end) => end,
            None => from
                .checked_add(OPEN_SERIES)
                .ok_or_else(|| "the event ends past representable time".to_owned())?,
        };
        Ok((from, end))
    }
}
