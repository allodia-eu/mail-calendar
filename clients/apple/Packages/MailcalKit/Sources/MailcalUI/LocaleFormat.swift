// Sizes and lists in the app's language: `ByteCountFormatter` and `ListFormatter` format in
// `Locale.current`, which stays English in a Dutch app (docs/timestamps.md says why), so a
// Dutch notice read "a.pdf, b.pdf, and c.pdf".

import Foundation
import MailcalBindings

/// A file size as a person reads it ("1,2 MB" in Dutch).
func fileSizeText(_ bytes: Int64, locale: Locale = L10n.appLocale) -> String {
    bytes.formatted(.byteCount(style: .file).locale(locale))
}

/// The locale a date and time picker formats in: the app's language on the clock chosen under
/// General. A picker otherwise takes the host's region, and a German app showed "7/12/2026".
func pickerLocale(use24Hour: Bool) -> Locale {
    L10n.appLocale.clock(use24Hour: use24Hour)
}

/// Names joined into a sentence's list ("a, b en c" in Dutch).
func joinedList(_ items: [String], locale: Locale = L10n.appLocale) -> String {
    items.formatted(.list(type: .and).locale(locale))
}
