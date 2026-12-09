// The scheduling assistant as the core draws it (docs/scheduling-assistant.md): its snapshot, the
// rooms, and the intents an editor sends. Nothing is cached here: each is read from the core's
// memory when it is drawn, and every intent returns at once.

using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
    /// <summary>Raised on <c>Surface.Scheduling</c>: the assistant and its rooms read again.</summary>
    internal event Action? SchedulingChanged;

    /// <summary>What the assistant draws, or <c>null</c> while no session holds a time.</summary>
    internal SchedulingSnapshot? SchedulingSnapshot() => _app?.SchedulingSnapshot();

    /// <summary>The rooms of the session's account, once they were asked for.</summary>
    internal SchedulingRooms? SchedulingRooms() => _app?.SchedulingRooms();

    /// <summary>A change in the editor the assistant follows. Returns at once.</summary>
    internal void Schedule(SchedulingIntent intent) => _app?.Dispatch(new Intent.Scheduling(intent));

    private void RaiseSchedulingChanged() => SchedulingChanged?.Invoke();
}
