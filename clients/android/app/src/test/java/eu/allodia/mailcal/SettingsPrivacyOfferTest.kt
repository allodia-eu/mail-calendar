package eu.allodia.mailcal

import org.junit.Assert.assertEquals
import org.junit.Test

// Privacy holds only the usage-statistics switch, so a build that offers no analytics (the core's
// `analyticsAvailable()`, docs/analytics.md) has no Privacy category at all.
class SettingsPrivacyOfferTest {
    @Test
    fun privacy_is_in_the_hub_only_where_the_build_offers_analytics() {
        assertEquals(false, SettingsCategory.PRIVACY in SettingsCategory.shown(allodiaAvailable = false, analyticsOffered = false))
        assertEquals(true, SettingsCategory.PRIVACY in SettingsCategory.shown(allodiaAvailable = false, analyticsOffered = true))
    }
}
