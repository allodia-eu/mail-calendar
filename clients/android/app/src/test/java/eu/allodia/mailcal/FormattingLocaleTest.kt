package eu.allodia.mailcal

import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Test

class FormattingLocaleTest {
    @Test
    fun english_chosen_in_the_app_writes_the_day_before_the_month() {
        val locale = formattingLocale(Locale.forLanguageTag("en"))
        assertEquals("en-GB", locale.toLanguageTag())
        val day = LocalDate.of(2026, 12, 3)
        assertEquals(
            "3 December 2026",
            day.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.LONG).withLocale(locale)),
        )
    }

    @Test
    fun portuguese_is_european_and_the_others_keep_their_code() {
        assertEquals("pt-PT", formattingLocale(Locale.forLanguageTag("pt")).toLanguageTag())
        assertEquals("nl", formattingLocale(Locale.forLanguageTag("nl")).toLanguageTag())
    }

    @Test
    fun a_host_locale_with_a_region_is_left_alone() {
        // A "system" choice follows the host, whose locale carries its region.
        assertEquals("en-US", formattingLocale(Locale.forLanguageTag("en-US")).toLanguageTag())
        assertEquals("pt-BR", formattingLocale(Locale.forLanguageTag("pt-BR")).toLanguageTag())
    }
}
