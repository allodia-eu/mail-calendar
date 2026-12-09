// The time an edited meeting had when its editor opened, which the scheduling assistant is told so
// that the meeting's own busy period is drawn as itself and is no clash
// (docs/scheduling-assistant.md, rule 7).
using System;

namespace Allodia.Mailcal.Calendar;

internal sealed partial class EventEditorState
{
    /// <summary>
    /// The start and end the event had when the editor opened, as wall clocks in <see cref="Zone"/>;
    /// <c>null</c> for a new event and for an all-day one.
    /// </summary>
    internal (DateTime Start, DateTime End)? Opened { get; private init; }
}
