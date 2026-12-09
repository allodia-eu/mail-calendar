//! What is known about one person on one day, and the blocks that make of it.
//!
//! A server answers busy periods and never "free": free is only the absence of a period inside
//! the window it answered for. So a day is [`Knowledge::Unasked`] until an answer holds it, and a
//! stretch of a day outside the answered window is **no information**, never free.

use engine_api::{BusyKind, BusyUnknown, PersonBusy, TimeZoneId, UtcRange};

use super::instants::{DAY_MINUTES, ceil, floor, wall_minute};

/// Why a server gave no busy times for somebody.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnknownReason {
    /// Not a person this server knows.
    NotFound,
    /// The server knows them and will not say, to this account.
    NotPermitted,
    /// The range asked is wider than the server answers for.
    RangeTooLarge,
    /// The server skipped them, failed for them or left them out of its answer.
    NotAnswered,
}

impl From<&BusyUnknown> for UnknownReason {
    fn from(reason: &BusyUnknown) -> Self {
        match reason {
            BusyUnknown::NotFound => Self::NotFound,
            BusyUnknown::NotPermitted => Self::NotPermitted,
            BusyUnknown::RangeTooLarge => Self::RangeTooLarge,
            _ => Self::NotAnswered,
        }
    }
}

/// What a block of a row says about its time.
///
/// The strength order, strongest first, decides what is drawn where two periods overlap:
/// out of office, busy, this meeting, unavailable, tentative, working elsewhere
/// ([`Self::strength`]). [`Self::NoInformation`] never overlaps a period: it is the time outside
/// the window the server answered for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    /// Busy.
    Busy,
    /// Busy, but tentatively.
    Tentative,
    /// Out of office.
    OutOfOffice,
    /// Working, but not at the usual place. Does not stop a meeting.
    WorkingElsewhere,
    /// Not bookable: outside working hours, or blocked by the server.
    Unavailable,
    /// The meeting being edited, where the server holds it as a busy period of exactly its own
    /// span. Drawn, and never a clash with itself.
    ThisMeeting,
    /// Nothing is known about this time.
    NoInformation,
}

impl BlockKind {
    /// The kind of `kind`; a spelling the engine does not name is busy, the cautious reading.
    #[must_use]
    pub fn of(kind: &BusyKind) -> Self {
        match kind {
            BusyKind::Tentative => Self::Tentative,
            BusyKind::OutOfOffice => Self::OutOfOffice,
            BusyKind::WorkingElsewhere => Self::WorkingElsewhere,
            BusyKind::Unavailable => Self::Unavailable,
            _ => Self::Busy,
        }
    }

    /// How strongly the kind wins where periods overlap; higher wins.
    #[must_use]
    pub const fn strength(self) -> u8 {
        match self {
            Self::OutOfOffice => 6,
            Self::Busy => 5,
            Self::ThisMeeting => 4,
            Self::Unavailable => 3,
            Self::Tentative => 2,
            Self::WorkingElsewhere => 1,
            Self::NoInformation => 0,
        }
    }

    /// Whether somebody with this kind of period cannot take a meeting. Working elsewhere does
    /// not stop one.
    #[must_use]
    pub const fn blocks(self) -> bool {
        !matches!(
            self,
            Self::WorkingElsewhere | Self::NoInformation | Self::ThisMeeting
        )
    }
}

/// One answer a session holds: what a server said, over the days it was asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    /// The days asked about, whole days in the editor's zone.
    pub range: UtcRange,
    /// Which answer this is; the higher is the newer.
    pub serial: u64,
    /// What the server said.
    pub busy: PersonBusy,
}

/// What is known about a person on one local day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Knowledge {
    /// No answer holds the day yet.
    Unasked,
    /// The server gave no busy times.
    Unknown(UnknownReason),
    /// The server answered for `window`, in epoch minutes, with these periods.
    Answered {
        window: (i64, i64),
        periods: Vec<(i64, i64, BlockKind)>,
    },
}

/// What the newest answer holding the day `[start, end)` (epoch minutes) says.
///
/// `original` is the span, in epoch minutes, of the meeting being edited: a busy or tentative
/// period of exactly that span is [`BlockKind::ThisMeeting`].
pub(super) fn knowledge(held: &[Held], day: (i64, i64), original: Option<(i64, i64)>) -> Knowledge {
    let newest = held
        .iter()
        .filter(|answer| floor(answer.range.start()) <= day.0 && day.1 <= ceil(answer.range.end()))
        .max_by_key(|answer| answer.serial);
    match newest.map(|answer| &answer.busy) {
        None => Knowledge::Unasked,
        Some(PersonBusy::Unknown { reason, .. }) => Knowledge::Unknown(reason.into()),
        Some(PersonBusy::Answered { window, periods }) => Knowledge::Answered {
            window: (ceil(window.start()), floor(window.end())),
            periods: periods
                .iter()
                .map(|period| {
                    let (from, to) = (floor(period.span.start()), ceil(period.span.end()));
                    let kind = match BlockKind::of(&period.kind) {
                        BlockKind::Busy | BlockKind::Tentative if original == Some((from, to)) => {
                            BlockKind::ThisMeeting
                        }
                        kind => kind,
                    };
                    (from, to, kind)
                })
                .collect(),
        },
        // A state the engine may add: nothing is known.
        Some(_) => Knowledge::Unknown(UnknownReason::NotAnswered),
    }
}

/// One drawn block: a stretch of one day's column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// Which day column, an index into the grid's days.
    pub day: u32,
    /// Wall-clock minutes from midnight where the block starts, `0..1440`.
    pub start_minutes: u32,
    /// Wall-clock minutes where it ends, `1..=1440`, after the start.
    pub end_minutes: u32,
    /// What the block says.
    pub kind: BlockKind,
}

/// The blocks of one answered or unanswered day: `day_index` is its column, `span` the epoch
/// minutes it covers. A day nothing is known about is one block of no information.
pub(super) fn day_blocks(
    knowledge: &Knowledge,
    day_index: u32,
    span: (i64, i64),
    zone: &TimeZoneId,
) -> Vec<Block> {
    let whole = |kind| Block {
        day: day_index,
        start_minutes: 0,
        end_minutes: 1440,
        kind,
    };
    let Knowledge::Answered { window, periods } = knowledge else {
        return vec![whole(BlockKind::NoInformation)];
    };
    let covered = (window.0.max(span.0), window.1.min(span.1));
    if covered.0 >= covered.1 {
        return vec![whole(BlockKind::NoInformation)];
    }
    // Pieces in epoch minutes: the periods clipped to what was covered, and the gaps.
    let mut pieces: Vec<(i64, i64, BlockKind)> = Vec::new();
    if span.0 < covered.0 {
        pieces.push((span.0, covered.0, BlockKind::NoInformation));
    }
    pieces.extend(strongest(periods, covered));
    if covered.1 < span.1 {
        pieces.push((covered.1, span.1, BlockKind::NoInformation));
    }
    let mut blocks: Vec<Block> = Vec::new();
    for (from, to, kind) in pieces {
        let (Some(start), Some(end)) = (
            wall_minute(from, span.1, zone),
            wall_minute(to, span.1, zone),
        ) else {
            return vec![whole(BlockKind::NoInformation)];
        };
        // Where the clock goes back, a stretch of the repeated hour ends at a wall clock that is
        // not after its start, and a stretch crossing it shows shorter than it is: it keeps its
        // real length from where it starts.
        let end = end.max((start + (to - from)).min(DAY_MINUTES));
        if end <= start {
            continue;
        }
        let (start, end) = (to_u32(start), to_u32(end.min(DAY_MINUTES)));
        match blocks.last_mut() {
            Some(last) if last.kind == kind && last.end_minutes == start => {
                last.end_minutes = end;
            }
            _ => blocks.push(Block {
                day: day_index,
                start_minutes: start,
                end_minutes: end,
                kind,
            }),
        }
    }
    blocks
}

fn to_u32(minutes: i64) -> u32 {
    u32::try_from(minutes.max(0)).unwrap_or(0)
}

/// The periods clipped to `covered`, cut where the strongest kind changes, in time order. Time
/// no period holds is left out.
fn strongest(periods: &[(i64, i64, BlockKind)], covered: (i64, i64)) -> Vec<(i64, i64, BlockKind)> {
    let clipped: Vec<(i64, i64, BlockKind)> = periods
        .iter()
        .map(|&(from, to, kind)| (from.max(covered.0), to.min(covered.1), kind))
        .filter(|&(from, to, _)| from < to)
        .collect();
    let mut cuts: Vec<i64> = clipped
        .iter()
        .flat_map(|&(from, to, _)| [from, to])
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut out: Vec<(i64, i64, BlockKind)> = Vec::new();
    for pair in cuts.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let Some(kind) = clipped
            .iter()
            .filter(|&&(start, end, _)| start <= from && to <= end)
            .map(|&(_, _, kind)| kind)
            .max_by_key(|kind| kind.strength())
        else {
            continue;
        };
        match out.last_mut() {
            Some(last) if last.2 == kind && last.1 == from => last.1 = to,
            _ => out.push((from, to, kind)),
        }
    }
    out
}
