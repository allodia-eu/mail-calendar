// A time typed into the event editor's start or end (docs/event-editor.md §2) becomes the minutes
// the core is sent, in the shapes people type, and anything that names no time becomes nothing.

import Testing

@testable import MailcalUI

@Suite struct TypedClockTimeTests {
    @Test(arguments: [
        ("11:15", 675), ("11.15", 675), ("11h15", 675), ("1115", 675), ("930", 570), ("9", 540),
        ("09:00", 540), ("0:00", 0), ("23:59", 1439), (" 7:05 ", 425),
        ("9:30 pm", 1290), ("9pm", 1260), ("9 P.M.", 1260), ("12 am", 0), ("12pm", 720),
        ("12:30 AM", 30), ("11:30 (1 h 30 min)", 690),
    ])
    func aTypedTimeIsItsMinutes(text: String, minutes: Int) {
        #expect(typedClockTime(text) == minutes)
    }

    @Test(arguments: ["", "nonsense", "24:00", "11:60", "13 pm", "0 am", "12345", "1:2:3", "١١:١٥", "11:"])
    func textThatNamesNoTimeIsNothing(text: String) {
        #expect(typedClockTime(text) == nil)
    }
}
