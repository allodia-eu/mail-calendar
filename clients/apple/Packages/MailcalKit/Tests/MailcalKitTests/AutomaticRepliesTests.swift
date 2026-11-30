// What Settings → Automatic replies keeps and says between two reads of the core's record
// (docs/automatic-replies.md rules 7, 8 and 13): the editor's reads in order, the load script, the
// day and time text a picker sends back, the clock it shows, and every outcome in words.

import Foundation
import MailcalBindings
import Testing

@testable import MailcalUI

@Suite struct AutomaticRepliesTests {
    /// A read that saw nothing new, started while another is between its trips, waits for it: Done
    /// never goes before the last keystrokes.
    @Test func whatWaitsRunsAfterEveryReadBeforeIt() {
        var sync = AutomaticReplyEditorSync<String>()
        let load = sync.load(1)
        sync.seeded(load, count: 4)
        let first = sync.begin("sample")
        let typed = sync.counted(first, count: 6)
        #expect(typed, "typed: the HTML is read")
        let done = sync.begin("done")
        let again = sync.counted(done, count: 6)
        #expect(!again, "nothing new since")
        let early = sync.end()
        #expect(early.isEmpty, "the sample's HTML is still on its way")
        #expect(sync.written(first) == 1, "sent over the seed it was written on")
        let after = sync.end()
        #expect(after == ["sample", "done"], "then Done, in order")
    }

    @Test func aReadBegunBeforeALoadIsDropped() {
        var sync = AutomaticReplyEditorSync<Int>()
        let load = sync.load(1)
        sync.seeded(load, count: 4)
        let read = sync.begin(0)
        let typed = sync.counted(read, count: 5)
        #expect(typed)
        _ = sync.load(2)
        #expect(sync.written(read) == nil, "the old words never reach the new message")
        let late = sync.begin(0)
        let stale = sync.counted(read, count: 9)
        #expect(!stale, "nor its count")
        let seeding = sync.counted(late, count: 9)
        #expect(!seeding, "nothing counts before the load's own count")
    }

    @Test func theLoadLeftIsTheBaselineNotAnEdit() {
        var sync = AutomaticReplyEditorSync<Int>()
        #expect(sync.reloads(1))
        let load = sync.load(1)
        #expect(!sync.reloads(1), "typing moves no seed")
        #expect(sync.reloads(2))
        let stale = sync.load(2)
        let latest = sync.load(3)
        sync.seeded(stale, count: 1)
        sync.seeded(load, count: 1)
        let read = sync.begin(0)
        let older = sync.counted(read, count: 1)
        #expect(!older, "an older load's count sets nothing")
        sync.seeded(latest, count: 7)
        let same = sync.counted(read, count: 7)
        #expect(!same)
        let moved = sync.counted(read, count: 8)
        #expect(moved)
        #expect(sync.written(read) == 3, "sent over the seed loaded last")
    }

    @Test func aBaselineThatCouldNotBeReadIsTheFirstCountThatCan() {
        var sync = AutomaticReplyEditorSync<Int>()
        let load = sync.load(1)
        sync.seeded(load, count: nil)
        let read = sync.begin(0)
        let first = sync.counted(read, count: 3)
        #expect(!first, "the first count read is the baseline")
        let unread = sync.counted(read, count: nil)
        #expect(!unread, "a count that could not be read is no edit")
        let moved = sync.counted(read, count: 4)
        #expect(moved)
    }

    @Test func withNothingReadingWhatWaitsRunsAtOnce() {
        var sync = AutomaticReplyEditorSync<String>()
        _ = sync.begin("close")
        #expect(sync.end() == ["close"])
        #expect(sync.end().isEmpty, "an extra end runs nothing twice")
    }

    @Test func htmlLoadsAsTheBodyAndTextIntoAnEmptyOne() {
        let html = AutomaticReplyEditor.loadScript(.html(html: "<p>Away \"till\" Monday</p>"), placeholder: "Write")
        // A JSON string literal: `/` comes escaped, which a script reads as `/`.
        #expect(html == #"window.setSignatureBody("<p>Away \"till\" Monday<\/p>", "Write");"#)
        let text = AutomaticReplyEditor.loadScript(.text(text: "Away\nBack Monday"), placeholder: "Write")
        #expect(text == #"window.setSignatureBody("", "Write");window.setPlainText("Away\nBack Monday");"#)
    }

    @Test func theHtmlWrittenIsReadFromTheBundleAnswer() {
        #expect(AutomaticReplyEditor.writtenHTML(#"{"body_html":"<p>Hi</p>","body_plain":"Hi"}"#) == "<p>Hi</p>")
        #expect(AutomaticReplyEditor.writtenHTML(nil) == nil, "not parsed yet")
        #expect(AutomaticReplyEditor.writtenHTML(#"{"body_plain":"Hi"}"#) == nil)
    }

    /// The picker shows the day and time the core holds, whatever the device's zone, and sends
    /// back the same text.
    @Test func aDayAndATimeRoundTripThroughThePicker() throws {
        let day = try #require(MomentClock.date(fromDay: "2026-03-29"))
        #expect(MomentClock.day(from: day) == "2026-03-29")
        #expect(MomentClock.date(fromDay: "not a day") == nil)
        #expect(MomentClock.time(from: MomentClock.date(fromTime: "02:30")) == "02:30")
        #expect(MomentClock.time(from: MomentClock.date(fromTime: "23:59")) == "23:59")
        #expect(MomentClock.time(from: MomentClock.date(fromTime: "")) == "00:00")
    }

    /// Today is the display zone's, not the device's: late on the 30th in New York is the 1st in
    /// Tokyo.
    @Test func todayIsTheDisplayZones() throws {
        let instant = try #require(ISO8601DateFormatter().date(from: "2026-11-30T23:30:00-05:00"))
        #expect(MomentClock.today(in: "America/New_York", now: instant) == "2026-11-30")
        #expect(MomentClock.today(in: "Asia/Tokyo", now: instant) == "2026-12-01")
    }

    /// The time picker follows the clock chosen under General, not the region's.
    @Test func theClockFollowsTheSetting() throws {
        let noon = MomentClock.date(fromTime: "13:05")
        let format = { (locale: Locale) in
            noon.formatted(Date.FormatStyle(timeZone: MomentClock.utc).hour().minute().locale(locale))
        }
        let us = Locale(identifier: "en_US")
        #expect(format(us.clock(use24Hour: true)).contains("13"))
        let dutch = Locale(identifier: "nl_NL")
        #expect(!format(dutch.clock(use24Hour: false)).contains("13"))
    }

    @Test func everyOutcomeIsWorded() {
        func outcome(_ change: AutomaticRepliesChangeKind, _ result: AutomaticReplyResult) -> AutomaticRepliesOutcome {
            AutomaticRepliesOutcome(serial: 1, accountId: "a", change: change, result: result, transient: false)
        }
        let saved = outcome(.save, .saved(rules: nil))
        #expect(AutomaticRepliesWords.outcome(saved) == [L10n.automatic_replies_outcome_saved()])
        #expect(!AutomaticRepliesWords.isFailure(saved))
        let rules = outcome(.save, .saved(rules: .switchedOff))
        #expect(AutomaticRepliesWords.outcome(rules)
            == [L10n.automatic_replies_outcome_saved(), L10n.automatic_replies_rules_switched_off()])
        #expect(!AutomaticRepliesWords.isFailure(rules), "the reply was written")
        let off = outcome(.turnOff, .saved(rules: nil))
        #expect(AutomaticRepliesWords.outcome(off) == [L10n.automatic_replies_outcome_turned_off()])
        let refused = outcome(.save, .refused(failure: .storageFull))
        #expect(AutomaticRepliesWords.outcome(refused)
            == [L10n.automatic_replies_outcome_not_saved(), L10n.automatic_replies_failure_storage_full()])
        #expect(AutomaticRepliesWords.isFailure(refused))
        #expect(AutomaticRepliesWords.isFailure(outcome(.save, .changedElsewhere)))
        #expect(AutomaticRepliesWords.isFailure(outcome(.save, .mayHaveSaved)))
        #expect(AutomaticRepliesWords.isFailure(outcome(.save, .accountGone)))
    }

    @Test func anAccountNamesWhatItDoesNotOffer() {
        let offered = AutomaticRepliesAccount(accountId: "a", email: "a@test.local", offer: .offered)
        #expect(AutomaticRepliesWords.account(offered) == "a@test.local")
        let not = AutomaticRepliesAccount(accountId: "b", email: "b@test.local", offer: .notOffered)
        #expect(AutomaticRepliesWords.account(not)
            == "b@test.local · \(L10n.automatic_replies_offer_not_offered())")
    }
}
