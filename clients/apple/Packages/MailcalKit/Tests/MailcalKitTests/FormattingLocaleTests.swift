// Which locale dates are written in (docs/timestamps.md): a language chosen in the app formats in
// the catalog's variant, British English and European Portuguese, and a `system` choice follows
// the host, an American host's English included.

import Foundation
import MailcalBindings
import Testing

@testable import MailcalUI

private let day = Date(timeIntervalSince1970: 1_796_299_200) // 2026-12-03 12:00 UTC

private func longDate(_ locale: Locale) -> String {
    day.formatted(Date.FormatStyle(date: .long, time: .omitted, locale: locale,
                                   timeZone: TimeZone(identifier: "UTC")!))
}

@Suite struct FormattingLocaleTests {

    @Test func chosenEnglishIsBritishWhateverTheHost() {
        let locale = L10n.formattingLocale(chosen: "en", preferred: ["en-US"], hostRegion: "US")
        #expect(longDate(locale) == "3 December 2026")
    }

    @Test func chosenPortugueseIsEuropean() {
        let locale = L10n.formattingLocale(chosen: "pt", preferred: ["pt-BR"], hostRegion: "BR")
        #expect(locale.identifier == "pt-PT" || locale.identifier == "pt_PT")
    }

    @Test func systemFollowsAnAmericanHost() {
        let locale = L10n.formattingLocale(chosen: nil, preferred: ["en-US"], hostRegion: "US")
        #expect(longDate(locale) == "December 3, 2026")
    }

    @Test func systemGivesABareHostLanguageTheHostsRegion() {
        let locale = L10n.formattingLocale(chosen: nil, preferred: ["en"], hostRegion: "US")
        #expect(longDate(locale) == "December 3, 2026")
    }

    @Test func systemFormatsInTheFirstHostLanguageTheCatalogShips() {
        let locale = L10n.formattingLocale(chosen: nil, preferred: ["sv-SE", "nl-NL"], hostRegion: "SE")
        #expect(longDate(locale) == "3 december 2026")
    }

    @Test func aHostWithNoCatalogLanguageFormatsTheBaseLanguage() {
        let locale = L10n.formattingLocale(chosen: nil, preferred: ["sv-SE"], hostRegion: nil)
        #expect(longDate(locale) == "3 December 2026")
    }

    @Test func sizesAndListsFollowTheLocaleGiven() {
        let dutch = Locale(identifier: "nl")
        #expect(joinedList(["a.pdf", "b.pdf", "c.pdf"], locale: dutch) == "a.pdf, b.pdf en c.pdf")
        #expect(fileSizeText(1_200_000, locale: dutch).contains("1,2"))
    }
}
