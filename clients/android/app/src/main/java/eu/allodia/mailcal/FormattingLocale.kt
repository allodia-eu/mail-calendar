// The locale dates are written in (docs/timestamps.md): the configuration's own, and for a language
// chosen in the app its catalog variant. The per-app locale the picker writes is a bare catalog code
// ("en"), which CLDR formats the American way ("November 30, 2026") beside British copy, so a bare
// code formats as its formatting tag ("en-GB", "pt-PT"). A locale with a region is the host's own,
// which a "system" choice follows.
package eu.allodia.mailcal

import android.content.res.Configuration
import java.util.Locale

internal fun formattingLocale(locale: Locale): Locale =
    if (locale.country.isEmpty() && locale.language in L10n.LOCALES) {
        Locale.forLanguageTag(L10n.formattingTag(locale.language))
    } else {
        locale
    }

internal fun formattingLocale(configuration: Configuration): Locale =
    formattingLocale(configuration.locales.takeIf { !it.isEmpty }?.get(0) ?: Locale.getDefault())
