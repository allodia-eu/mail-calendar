// One section of the event editor with its leading icon: a 40dp column that holds the icon, so
// every section's content starts at the same indent whether it has an icon or not (docs/icons.md,
// "Event editor"). The icon only decorates: the row already carries its label.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

internal val ICON_COLUMN = 40.dp

/** [icon] is `null` for a section with none: its content still starts past the icon column. */
@Composable
internal fun FormRow(
    icon: Int?,
    tag: String,
    modifier: Modifier = Modifier,
    iconTop: Dp = 12.dp,
    content: @Composable ColumnScope.() -> Unit,
) {
    Row(modifier.fillMaxWidth()) {
        Box(Modifier.width(ICON_COLUMN).padding(top = iconTop)) {
            if (icon != null) {
                Icon(
                    painter = painterResource(icon),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(24.dp).testTag("form-icon-$tag"),
                )
            }
        }
        Column(Modifier.weight(1f), content = content)
    }
}
