// The state of a modal sheet that opens fully, for every sheet that has no half-open stop.
package eu.allodia.mailcal

import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.SheetState
import androidx.compose.material3.SheetValue
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable

/** A modal sheet's state that opens it fully: hidden or expanded, never half open. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun rememberFullSheetState(): SheetState =
    rememberBottomSheetState(SheetValue.Hidden, enabledValues = setOf(SheetValue.Hidden, SheetValue.Expanded))
