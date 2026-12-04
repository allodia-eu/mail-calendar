// How the grid settles, and how the month turns its page.
//
// What makes rapid swiping feel unbreakable is the settle, not a threshold: Samsung Calendar's page
// turn takes 0.02 to 0.15 s, so a new flick never lands on a grid still gliding from the last one.
package eu.allodia.mailcal

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.foundation.gestures.TargetedFlingBehavior
import androidx.compose.foundation.pager.PagerDefaults
import androidx.compose.foundation.pager.PagerState
import androidx.compose.runtime.Composable

/**
 * How far you must drag before the **month** turns, as a fraction of the page.
 *
 * Compose's default is `0.5`, half the screen, which feels like wading. The floor is set by the
 * opposite failure: low enough, and an idle horizontal wobble turns the month under you. The time
 * grid has no threshold at all, it lands on the nearest day.
 */
internal const val PAGE_TURN_THRESHOLD = 1f / 6f

/**
 * How the grid lands on a day, and the month on a page.
 *
 * Compose's default is a soft spring (`StiffnessMediumLow`) that takes the best part of half a second
 * to arrive. This sits between `StiffnessMedium` and `StiffnessHigh`, and lands in about a tenth of a
 * second. Critically damped (**no bounce**) is deliberate: a column that springs past its own place and
 * comes back makes the day headings visibly overshoot the columns beneath them.
 */
private const val SNAP_STIFFNESS = 4000f

internal fun <T> snapSpec() = spring<T>(
    dampingRatio = Spring.DampingRatioNoBouncy,
    stiffness = SNAP_STIFFNESS,
)

/**
 * The fling behaviour the **month** pager uses.
 *
 * It turns by [PAGE_TURN_THRESHOLD] and [snapSpec].
 */
@Composable
internal fun calendarFlingBehavior(state: PagerState): TargetedFlingBehavior =
    PagerDefaults.flingBehavior(
        state = state,
        snapPositionalThreshold = PAGE_TURN_THRESHOLD,
        snapAnimationSpec = snapSpec(),
    )
