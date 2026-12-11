# Creating and editing an event

How a desktop client creates, reads and edits an event: a **flyout** for the quick case, a **peek**
for a click on an event, and an **editor window** for everything else. The phone editors keep their
own full-screen form, built on the same core draft.

The core holds the draft and every rule over it (`mailcal_bindings::EventDraft`,
[`event_draft.rs`](../crates/mailcal-bindings/src/event_draft.rs)); a client draws the draft's view
and sends each change back. Scope, repeat and invitation rules are [`calendar.md`](calendar.md)'s;
the meeting row is [`conferencing.md`](conferencing.md)'s; busy times are
[`scheduling-assistant.md`](scheduling-assistant.md)'s.

## 1. One draft, decided in the core

- **The core opens the draft.** `MailcalApp::event_draft_new(at)` for a new event: at the next whole
  hour for the New event button (`EventDraftAt::Now`), on the drawn slot for a drag
  (`EventDraftAt::Slot`), or on a day (`EventDraftAt::Day`). `MailcalApp::event_draft_edit(account,
  key, occurrence, scope)` for an edit, already scoped (§3). The default calendar, the time zone,
  the event's values and what the draft offers all come from there.
- **Every change goes through the core.** A control sends an `EventDraftChange` and draws the
  `EventDraftView` that `event_draft_change` and `event_draft_view` return. Moving the start moves
  the end with it; turning All day on and off keeps a sensible span; a calendar is picked only on a
  new event. No client does its own date arithmetic over the draft.
- **The view says what to draw.** `offers_repeat`, `offers_invitees`, `offers_all_day` (a new
  event only: an edit writes its times in the form the stored event has), `can_change_calendar`,
  `meeting` (the meeting row, or none), the start and end choices, and `problems` (no title; an end
  before the start). A client hides what the view does not offer instead of disabling it.
- **The core builds the write.** `event_draft_save(draft, words)` returns the intent to dispatch, or
  nothing while the view lists a problem; the client says why from `problems`. Before a save to a
  whole series, `MailcalApp::event_draft_series_warning` answers whether the occurrences changed on
  their own will lose anything ([`calendar.md`](calendar.md), "Editing a series can throw away
  what the user did to one occurrence").

## 2. The three surfaces

**The flyout** opens beside the slot a drag drew on the grid, which stays drawn until the flyout
closes, under the New event button, or over a day a click in the month picked (a whole-day event
on that day, `EventDraftAt::Day`). It holds the calendar (a picker on a new event), the title,
*Add attendees* where the calendar can invite, the day and times with All day, the video meeting
where one is offered, the place and a few lines of notes. Its footer has *More options*, Discard
and Save; an expand button beside the calendar does what *More options* does. *More options* hands
the draft as it stands to the editor window, so nothing typed is lost. A click outside discards.

**The peek** opens beside the event a click opened: the title, the day and hours, how it repeats,
the place, Join for a video meeting, the answer to an invitation, and Edit and Delete where the
event can be written. Its expand button opens the detail window, which says everything and carries
the same Edit and Delete. Where the detail is a dialog, which cannot hold a menu (Windows), its Edit
and Delete on one occurrence ask *This event · All events* as a question instead.

**The editor window** opens from *More options* and from Edit. Its actions stand in an **action
bar** under the title bar (below). The form, top to bottom: the scope banner (§3), the calendar,
the title, the people, the day and times with All day, the repeat, the place, the video meeting,
and the notes, which fill the rest of the window. Closing the window asks as Discard does.

**The action bar is the core's** (`EventDraftView::actions`), shaped as the mail command bar is
([`command-bar.md`](command-bar.md), rules 1, 2, 4 and 5): one full-width row of labelled icon
buttons under the title bar, the sections in order with a divider between them, labels that never
wrap, and items that leave from the end into a ⋯ menu when the window is too narrow. A client adds
no item, removes none and enables none. It carries, in order:

- **Save**, disabled while the view lists a problem, with the first as its reason
  (`EventDraftActionBlock::Problem`).
- **Discard**, which asks first only when it would lose a change (`confirm`, from
  `EventDraftView::changed`); with nothing changed it closes at once.
- **Delete**, on an edit only (an edit opens only where the event can be written). It removes
  what the window edits, in the scope chosen at Edit: the occurrence, the whole series, or the
  event. It always asks first, naming which; `event_draft_delete(draft)` builds the intent.
- Past a divider, **Scheduling assistant**, wherever the draft offers invitees, since it edits who
  is invited in place. It is disabled, with the assistant's own reason
  (`EventDraftActionBlock::Scheduling`), where the calendar's account cannot be asked when people
  are busy. While the assistant shows, the same item goes back to the form.

Nothing else stands on the bar.

**Times are typed or picked from a list**: every half hour for the start, and for the end every
half hour after the start with the duration beside it ("11:30 (1 h 30 min)"). A start or end off
those steps is listed as it is. A time typed into the field is read by the core
(`event_time_parse`: "11:15", "1115", "11.15", "9pm") and sent as `StartTime` or `EndTime`; a text
that names no time is marked, and put back when the field is left. The end's day shows only when the event spans days or is all day; the window
always shows it.

**The notes are the shared editor bundle in its plain-text mode** (`setComposerPlainText`): no
toolbar, no formatting chord, a paste of text only, no picture, because an event's description is
stored as text. The flyout's few lines are a plain text field.

## 3. The scope is asked at Edit and Delete, not at Save

On one occurrence of a repeating series, Edit and Delete are each a menu of *This event · All
events*. Edit opens the editor already scoped (`EventDraftScope::Occurrence` or `Series`), and a
banner at the top says which: "You are editing one occurrence of a repeating series." or "Changes
apply to the whole series." Save asks nothing more. On one occurrence the editor offers no repeat
and no roster, since both belong to the series. Delete writes the answer picked, which replaces
the confirmation a one-off delete asks for. The rule and its reasons: [`calendar.md`](calendar.md),
"A repeating event is asked about, never guessed".

*This and following events* is not offered: the engine cannot split a series yet.

## 4. Matrix

| | Linux | macOS | Windows |
|---|---|---|---|
| Core draft (`event_draft_*`) | yes | yes | yes |
| Flyout on a drag and on New event | yes | yes | yes |
| Flyout on a click in a month day | yes | yes | yes |
| A time can be typed as well as picked | yes | yes | yes |
| Peek on a click | yes | yes | yes |
| Editor window with plain-text notes in the editor bundle | yes | yes | yes |
| Scope asked at Edit and Delete | yes | yes | yes |
| The editor window's action bar (`EventDraftView::actions`) | yes | yes | yes |

iOS, iPadOS and Android keep their full-screen editors. The agenda has no empty cell to click,
so it opens no flyout.

| Platform | Where |
|---|---|
| Linux | `clients/linux/src/ui/calendar/`: `flyout.rs`, `peek.rs`, `event_window.rs`, `event_actions.rs` (the action bar), `draft_fields.rs`, `event_notes.rs`, `editor.rs` (the handle on the draft), `when.rs` and `time_list.rs` |
| macOS | `clients/apple/Packages/MailcalKit/Sources/MailcalUI/Calendar/`: `EventSurfaces.swift` (which surface is open, and where), `EventFlyoutView.swift`, `EventPeekView.swift`, `EventEditorWindow.swift`, `EventActionBar.swift` (the action bar), `EventDraftFields.swift`, `EventTimeField.swift`, `EventNotesEditor.swift`, `EventDraftEditor.swift` (the handle on the draft) and `CalendarGridView.Surfaces.swift` (the held slot) |
| Windows | `clients/windows/Mailcal/`: `Dialogs/EventFlyout.cs`, `Dialogs/EventPeek.cs`, `Views/EventEditorWindow.cs`, `Views/EventActionBar.cs` (the action bar, over `Controls/CommandBarGroups.cs`), `Dialogs/EventDraftFields.cs`, `Dialogs/EventTimeRow.cs`, `Dialogs/EventNotesEditor.cs`, `Calendar/EventDraftEditor.cs` (the handle on the draft); wired in `Views/CalendarView.Events.cs` |
