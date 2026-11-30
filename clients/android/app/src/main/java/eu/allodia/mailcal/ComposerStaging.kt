package eu.allodia.mailcal

import java.io.File

/**
 * What a composer writes into the app's cache, and when it goes (docs/sending.md, "What a forward
 * carries", rule 5).
 *
 * The core's staged files sit in `composer-staging/<composition>` and the copies of picked files in
 * `composer-attachments`. Discard deletes the composer's own staging directory at once; every
 * other close leaves both, because a send or a save reads the files after the composer has handed
 * them over. The sweep at process start deletes what an earlier process left (anything older than the process), before any composer
 * can open.
 */
internal object ComposerStaging {
    const val STAGING = "composer-staging"
    const val ATTACHMENTS = "composer-attachments"

    /** A discarded composer's staged files. Only the directory named for it. */
    fun discard(cacheDir: File, composition: String) {
        if (composition.isEmpty() || '/' in composition || composition == "." || composition == "..") return
        File(File(cacheDir, STAGING), composition).deleteRecursively()
    }

    /**
     * What both directories held before `before` (epoch milliseconds, taken at process start), so
     * a sweep running on another thread never meets a composer opened since.
     */
    fun sweep(cacheDir: File, before: Long) {
        for (name in listOf(STAGING, ATTACHMENTS)) {
            File(cacheDir, name).listFiles()?.filter { it.lastModified() < before }
                ?.forEach { it.deleteRecursively() }
        }
    }
}
