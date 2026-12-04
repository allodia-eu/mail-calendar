// The event detail's time line follows the app, not the host (docs/timestamps.md): the clock from the
// 12/24-hour setting, the weekday and month from the app's language. A detail formatted with the
// host's own style passes on a machine whose region happens to agree, so each case here sets the
// two against each other.

import Foundation
import Testing

@testable import MailcalUI

@Suite struct EventDetailTimeTests {
    @Test func theClockFollowsTheSettingNotTheLocale() {
        // en_US writes 4:00 PM by default, en_GB 16:00; the setting wins over both.
        let twentyFour = detailTime(
            start: "2026-11-30T16:00:00", end: "2026-11-30T16:45:00", allDay: false,
            use24Hour: true, locale: Locale(identifier: "en_US")
        )
        #expect(twentyFour.contains("16:00 – 16:45"))
        let twelve = detailTime(
            start: "2026-11-30T16:00:00", end: "2026-11-30T16:45:00", allDay: false,
            use24Hour: false, locale: Locale(identifier: "en_GB")
        )
        #expect(twelve.contains("4:00 PM – 4:45 PM"))
    }

    @Test func theNamesFollowTheAppsLanguage() {
        let line = detailTime(
            start: "2026-11-30T16:00:00", end: "2026-11-30T16:45:00", allDay: false,
            use24Hour: true, locale: Locale(identifier: "nl")
        )
        #expect(line.contains("maandag"))
        #expect(line.contains("november"))
    }

    @Test func itReadsAsTheInvitationCardDoes() {
        // One rule for an event's "when", wherever it is shown.
        let detail = detailTime(
            start: "2026-11-30T16:00:00", end: "2026-11-30T16:45:00", allDay: false,
            use24Hour: true, locale: Locale(identifier: "en_GB")
        )
        let card = invitationWhen(
            startsAt: "2026-11-30T15:00:00Z", endsAt: "2026-11-30T15:45:00Z", allDay: false,
            zone: "Europe/Amsterdam", use24Hour: true, locale: Locale(identifier: "en_GB")
        )
        #expect(detail == card)
    }

    @Test func aOneDayAllDayEventReadsAsOneDate() {
        // The stored end is exclusive, the next day.
        let line = detailTime(
            start: "2026-11-30", end: "2026-12-01", allDay: true,
            use24Hour: true, locale: Locale(identifier: "en_GB")
        )
        #expect(!line.contains("–"))
        #expect(line.contains("30"))
    }
}
