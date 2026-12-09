// The scheduling assistant on the model (docs/scheduling-assistant.md): the snapshot and the rooms as
// the core last drew them, read again on every `Surface::Scheduling` signal, and what the assistant
// sends. The core debounces and decides every row, block and suggestion; nothing here does either.

import Foundation
import MailcalBindings

/// The assistant as last read, beside the open editor.
struct SchedulingState {
    /// `scheduling_snapshot()`, or `nil` while no editor is open.
    var snapshot: SchedulingSnapshot?
    /// `scheduling_rooms()`.
    var rooms = SchedulingRooms(state: .notAsked, rooms: [], coverage: .complete)
    /// What the open editor holds, as it last sent it: what the Mac's assistant window draws.
    var fields: SchedulingFields?
    /// A change made in the Mac's assistant window, for the editor to apply.
    var request: SchedulingRequest?
}

/// One change asked of the editor. Its own identity, so the same change asked twice is applied
/// twice.
struct SchedulingRequest: Equatable {
    let id = UUID()
    let edit: SchedulingEdit
}

extension MailboxModel {
    func reloadScheduling() {
        scheduling.snapshot = app?.schedulingSnapshot()
        scheduling.rooms = app?.schedulingRooms() ?? SchedulingState().rooms
    }

    /// Sends one scheduling intent. Returns at once.
    func sendScheduling(_ intent: SchedulingIntent) {
        app?.dispatch(intent: .scheduling(intent: intent))
    }

    /// An editor where a meeting can be organised opened, or its calendar changed: a new session
    /// for that calendar's account, told at once what the editor holds.
    func schedulingOpened(_ open: SchedulingIntent, fields: SchedulingFields) {
        sendScheduling(open)
        schedulingChanged(fields)
    }

    /// The editor's time or people changed. Sent on every change: the core waits until they stop.
    func schedulingChanged(_ fields: SchedulingFields) {
        scheduling.fields = fields
        sendScheduling(fields.update)
    }

    /// The editor closed, or can no longer organise a meeting: everything held is dropped.
    func schedulingClosed() {
        sendScheduling(.close)
        scheduling = SchedulingState()
    }

    /// The Mac's assistant window changed something: the editor applies it.
    func requestSchedulingEdit(_ edit: SchedulingEdit) {
        scheduling.request = SchedulingRequest(edit: edit)
    }
}
