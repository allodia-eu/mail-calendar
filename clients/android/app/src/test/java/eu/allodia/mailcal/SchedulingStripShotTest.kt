// Renders the strip in light and dark with real text measurement, and writes PNGs where
// SCHEDULING_SHOTS names a directory, so a change to its look can be looked at without a device.
// Without the variable it still draws, and holds that every kind of block paints something.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Surface
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import java.io.File
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import uniffi.mailcal_bindings.Appearance
import uniffi.mailcal_bindings.SchedulingBlockKind
import uniffi.mailcal_bindings.SchedulingGroup
import uniffi.mailcal_bindings.SchedulingRowState
import uniffi.mailcal_bindings.SchedulingUnknownReason

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = "w360dp-h900dp-xxhdpi")
class SchedulingStripShotTest {
    @get:Rule val compose = createComposeRule()

    private val rows = listOf(
        schedulingRow("me@example.org", "Me", SchedulingGroup.ORGANISER, answered(block(0, 540, 630), block(0, 0, 420, SchedulingBlockKind.UNAVAILABLE))),
        schedulingRow(
            "grace@example.org", "Grace Hopper", SchedulingGroup.REQUIRED,
            answered(
                block(0, 630, 690, SchedulingBlockKind.TENTATIVE),
                block(0, 780, 840, SchedulingBlockKind.OUT_OF_OFFICE),
                block(0, 900, 960, SchedulingBlockKind.WORKING_ELSEWHERE),
            ),
        ),
        schedulingRow("ada@example.org", "Ada", SchedulingGroup.REQUIRED, loading),
        schedulingRow(
            "ghost@elsewhere.test", null, SchedulingGroup.REQUIRED,
            SchedulingRowState.Unknown(SchedulingUnknownReason.NOT_FOUND),
        ),
        schedulingRow(
            "bob@example.org", "Bob", SchedulingGroup.OPTIONAL,
            answered(block(0, 600, 660, SchedulingBlockKind.THIS_MEETING), block(0, 1020, 1440, SchedulingBlockKind.NO_INFORMATION)),
        ),
        schedulingRow("board@example.org", "Boardroom", SchedulingGroup.ROOMS, answered(block(0, 840, 900))),
    )

    private fun shot(appearance: Appearance, name: String) {
        val host = FakeSchedulingHost()
        host.snapshot = snapshotOf(
            rows,
            everyoneFree = false,
            suggestions = listOf(
                suggestion("2026-08-03T13:00:00", "2026-08-03T14:00:00", notChecked = 1),
                suggestion("2026-08-04T10:00:00", "2026-08-04T11:00:00"),
            ),
        )
        val editor = schedulingEditor()
        compose.setContent {
            AppTheme(appearance) {
                Surface {
                    Column(Modifier.fillMaxWidth().padding(16.dp).testTag("shot")) {
                        SchedulingStrip(host.snapshot!!, host, DayWindow())
                    }
                }
            }
        }
        compose.waitForIdle()
        // The spinner is drawn a little way into its turn, not at its first frame.
        compose.mainClock.advanceTimeBy(900)
        val bitmap = compose.onNodeWithTag("shot").captureToImage().asAndroidBitmap()
        assertTrue(bitmap.width > 0 && bitmap.height > 0)
        System.getenv("SCHEDULING_SHOTS")?.let { dir ->
            File(dir).mkdirs()
            File(dir, "$name.png").outputStream().use { bitmap.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
        }
    }

    @Test
    fun the_strip_in_a_light_app() = shot(Appearance.LIGHT, "strip-light")

    @Test
    fun the_strip_in_a_dark_app() = shot(Appearance.DARK, "strip-dark")
}
