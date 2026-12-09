//! What a screen reader is told of the drawn timeline: each row's state and the blocks on the
//! days the meeting touches, and the chosen time. The picture is Cairo, so these words are the
//! only way it speaks.

use mailcal_bindings::{
    GridDay, SchedulingBlock, SchedulingBlockKind, SchedulingChosen, SchedulingRow,
    SchedulingRowState,
};

use super::roster::{reason_text, shown_name};
use crate::{l10n, ui::calendar::date::clock};

pub(super) fn kind_name(kind: SchedulingBlockKind) -> &'static str {
    match kind {
        SchedulingBlockKind::Busy => l10n::scheduling_block_busy(),
        SchedulingBlockKind::Tentative => l10n::scheduling_block_tentative(),
        SchedulingBlockKind::OutOfOffice => l10n::scheduling_block_out_of_office(),
        SchedulingBlockKind::WorkingElsewhere => l10n::scheduling_block_working_elsewhere(),
        SchedulingBlockKind::ThisMeeting => l10n::scheduling_block_this_meeting(),
        SchedulingBlockKind::Unavailable => l10n::scheduling_block_unavailable(),
        SchedulingBlockKind::NoInformation => l10n::scheduling_block_no_information(),
    }
}

fn span(start: u32, end: u32, use_24_hour: bool) -> String {
    format!(
        "{}–{}",
        clock(start, use_24_hour),
        clock(end % 1440, use_24_hour)
    )
}

/// The chosen time as the frame's accessible description.
pub(super) fn chosen_text(chosen: SchedulingChosen, use_24_hour: bool) -> String {
    span(chosen.start_minutes, chosen.end_minutes, use_24_hour)
}

fn on_meeting_days(block: &SchedulingBlock, chosen: SchedulingChosen) -> bool {
    let day = i64::from(block.day);
    day >= i64::from(chosen.start_day) && day <= i64::from(chosen.end_day)
}

/// A row as one sentence: the name, then its state or its blocks on the meeting's days, with the
/// day named when the meeting spans several.
pub(super) fn row_text(
    row: &SchedulingRow,
    days: &[GridDay],
    chosen: SchedulingChosen,
    use_24_hour: bool,
) -> String {
    let name = shown_name(row);
    match &row.state {
        SchedulingRowState::Loading { .. } => format!("{name}, {}", l10n::scheduling_loading()),
        SchedulingRowState::Unknown { reason } => format!("{name}, {}", reason_text(*reason)),
        SchedulingRowState::Answered { blocks } => {
            let several = chosen.start_day != chosen.end_day;
            let told: Vec<String> = blocks
                .iter()
                .filter(|block| on_meeting_days(block, chosen))
                .map(|block| {
                    let mut text = format!(
                        "{} {}",
                        kind_name(block.kind),
                        span(block.start_minutes, block.end_minutes, use_24_hour)
                    );
                    let date = usize::try_from(block.day)
                        .ok()
                        .and_then(|index| days.get(index));
                    if let Some(day) = date.filter(|_| several) {
                        text = format!("{text}, {}", day.date);
                    }
                    text
                })
                .collect();
            if told.is_empty() {
                format!("{name}, {}", l10n::scheduling_row_free())
            } else {
                format!("{name}, {}", told.join("; "))
            }
        }
    }
}

#[cfg(test)]
#[path = "spoken_tests.rs"]
mod tests;
