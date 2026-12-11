// The strip's quiet drawing (docs/scheduling-assistant.md rule 16): Busy keeps 3:1 against the
// surface in both schemes the app uses, no block is the accent at full strength, a block is two
// thirds of its row, and the name column takes a third of the sheet.
package eu.allodia.mailcal

import androidx.compose.material3.ColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.mailcal_bindings.SchedulingBlockKind

class SchedulingStripDrawTest {
    private fun contrast(a: Color, b: Color): Float {
        val (hi, lo) = listOf(a.luminance(), b.luminance()).sortedDescending()
        return (hi + 0.05f) / (lo + 0.05f)
    }

    private fun assertEdgeKeepsContrast(scheme: ColorScheme) {
        val style = kindStyle(SchedulingBlockKind.BUSY, scheme)
        assertEquals(1f, style.edge, 0f)
        val ratio = contrast(scheme.primary, scheme.surface)
        assertTrue("Busy's edge against the surface is $ratio:1", ratio >= 3f)
    }

    @Test
    fun busys_edge_keeps_three_to_one_against_the_surface_in_light_and_dark() {
        assertEdgeKeepsContrast(LightColors)
        assertEdgeKeepsContrast(DarkColors)
    }

    @Test
    fun no_fill_is_above_half_strength_and_the_frame_and_hatch_are_faint() {
        listOf(LightColors, DarkColors).forEach { scheme ->
            SchedulingBlockKind.entries.forEach { kind ->
                val alpha = blockFillAlpha(kindStyle(kind, scheme))
                assertTrue("$kind fills at $alpha", alpha <= 0.5f)
            }
            assertEquals(0.15f, kindStyle(SchedulingBlockKind.NO_INFORMATION, scheme).color.alpha, 0.001f)
        }
        assertEquals(0.12f, CHOSEN_FILL, 0.001f)
        assertTrue(CHOSEN_FILL <= 0.5f)
    }

    @Test
    fun a_block_is_two_thirds_of_its_row_and_centred() {
        val rect = SchedulingGeometry(40f).blockRect(block(0, 60, 120), height = 48f, min = 2f)
        assertEquals(32f, rect.height, 0.01f)
        assertEquals(8f, rect.top, 0.01f)
        assertEquals(8f, 48f - rect.bottom, 0.01f)
    }

    @Test
    fun the_name_column_is_a_third_of_the_width_and_never_narrower_than_its_floor() {
        assertEquals(120f, labelWidth(360.dp).value, 0.01f)
        assertEquals(200f, labelWidth(600.dp).value, 0.01f)
        assertEquals(112f, labelWidth(300.dp).value, 0.01f)
    }
}
