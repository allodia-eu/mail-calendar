// The signature editor through the body editor's shared window (BodyEditorWindow.kt): it still
// loads the stored HTML, takes pictures, and loads the body only after the labels, the pictures
// answer and the scheme, and opens with the caret in the body and the keyboard up.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import android.view.inputmethod.InputMethodManager
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.shadows.ShadowLooper
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(shadows = [RecordingWebViewShadow::class])
class SignatureEditorWindowTest {
    @get:Rule val compose = createComposeRule()

    @Test
    fun the_signature_editor_loads_its_stored_html_after_its_labels_pictures_and_scheme() {
        val ctx = RuntimeEnvironment.getApplication()
        compose.setContent {
            AppTheme {
                Column {
                    SignatureLibraryCard(
                        testSignaturesUi(
                            page = signaturesPage(signatures = listOf(signatureEntry("sig-work", "Work"))),
                            bodyHtml = { "<p>Regards</p>" },
                        ),
                    )
                }
            }
        }
        compose.onNodeWithTag(signatureEditTag("sig-work")).performClick()
        compose.waitForIdle()
        val (view, shadow) = dialogEditor()
        finishEditorPage(view, shadow)
        compose.waitForIdle()
        val scripts = shadow.scripts
        val seed = bodyEditorSeedScripts(BodyEditorSeed("<p>Regards</p>"), L10n.settings_signatures_placeholder(ctx)).single()
        val body = scripts.indexOf(seed)
        val pictures = scripts.indexOf("window.setComposerPicturesAllowed(true)")
        assertTrue("the stored HTML is loaded", body >= 0)
        assertTrue("a signature takes pictures", pictures >= 0)
        val labels = indexOfScript(scripts, "window.setComposerLabels(")
        assertTrue(body > labels)
        assertTrue(body > pictures)
        // The scheme the page's finishing sends, not the one drawn before it loaded.
        assertTrue(body > indexOfScript(scripts, "window.setComposerScheme(", after = labels))
    }

    @Test
    fun the_editor_opens_with_the_caret_in_the_body_and_the_keyboard_up() {
        val ctx = RuntimeEnvironment.getApplication()
        compose.setContent {
            AppTheme {
                Column {
                    SignatureLibraryCard(
                        testSignaturesUi(
                            page = signaturesPage(signatures = listOf(signatureEntry("sig-work", "Work"))),
                            bodyHtml = { "<p>Regards</p>" },
                        ),
                    )
                }
            }
        }
        compose.onNodeWithTag(signatureEditTag("sig-work")).performClick()
        compose.waitForIdle()
        val (view, shadow) = dialogEditor()
        finishEditorPage(view, shadow)
        compose.waitForIdle()
        ShadowLooper.idleMainLooper()
        assertTrue("the caret is put in the body", "window.focusComposerBody()" in shadow.scripts)
        assertTrue("the editor asks for the window's focus", shadow.focusRequests > 0)
        val ime = shadowOf(ctx.getSystemService(InputMethodManager::class.java))
        assertTrue("the keyboard is asked for", ime.isSoftInputVisible)
    }
}
