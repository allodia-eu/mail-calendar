package eu.allodia.mailcal

import java.io.File
import kotlin.io.path.createTempDirectory
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ComposerStagingTest {
    private fun staged(cache: File, vararg parts: String): File =
        File(cache, parts.joinToString("/")).apply {
            parentFile!!.mkdirs()
            writeText("bytes")
        }

    @Test
    fun a_discard_deletes_its_own_directory_and_no_other() {
        val cache = createTempDirectory().toFile()
        val mine = staged(cache, ComposerStaging.STAGING, "c-1", "file.txt")
        val other = staged(cache, ComposerStaging.STAGING, "c-2", "file.txt")

        ComposerStaging.discard(cache, "c-1")

        assertFalse(mine.parentFile!!.exists())
        assertTrue(other.exists())
    }

    @Test
    fun a_discard_never_leaves_the_staging_directory() {
        val cache = createTempDirectory().toFile()
        val other = staged(cache, ComposerStaging.STAGING, "c-2", "file.txt")
        val outside = staged(cache, "keep", "file.txt")

        for (name in listOf("", ".", "..", "../keep")) ComposerStaging.discard(cache, name)

        assertTrue(other.exists())
        assertTrue(outside.exists())
    }

    @Test
    fun the_sweep_deletes_what_an_earlier_process_staged_and_nothing_else() {
        val cache = createTempDirectory().toFile()
        val one = staged(cache, ComposerStaging.STAGING, "c-1", "file.txt")
        val picked = staged(cache, ComposerStaging.ATTACHMENTS, "uuid-name.txt")
        val other = staged(cache, "image_cache", "thumb.png")
        listOf(one.parentFile!!, picked).forEach { it.setLastModified(1_000) }

        ComposerStaging.sweep(cache, before = 2_000)

        assertFalse(one.exists())
        assertFalse(picked.exists())
        assertTrue(other.exists())
        ComposerStaging.sweep(File(cache, "missing"), before = 2_000)
    }

    @Test
    fun the_sweep_leaves_a_composer_opened_since_the_process_started() {
        val cache = createTempDirectory().toFile()
        val fresh = staged(cache, ComposerStaging.STAGING, "c-3", "file.txt")
        fresh.parentFile!!.setLastModified(5_000)

        ComposerStaging.sweep(cache, before = 2_000)

        assertTrue(fresh.exists())
    }
}
