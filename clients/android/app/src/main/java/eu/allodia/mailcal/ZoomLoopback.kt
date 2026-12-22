// Where a Zoom sign-in returns (docs/provider-oauth.md, "Zoom"): Zoom's public client returns only
// to a loopback address, at its /zoom path, never to an app's own scheme. So while its browser is
// out this host listens on 127.0.0.1 alone, takes the one request that is a sign-in's answer, and
// sends the Custom Tab on to this app's own scheme so the app comes back to the front. The answer
// itself goes to the core. Compose-free and catalog-free, so the JVM suite reaches it.
package eu.allodia.mailcal

import java.io.Closeable
import java.io.IOException
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket

internal class ZoomLoopback private constructor(
    private val server: ServerSocket,
    // Where the Custom Tab is sent once the answer has arrived, which brings this app back.
    private val returnTo: String,
    // Whether a request target is a sign-in's answer: the core's own test (`isOauthCallback`).
    private val isCallback: (String) -> Boolean,
) : Closeable {
    /** The address sent with Connect Zoom; the core asks Zoom to return to its /zoom path. */
    val redirectUri: String get() = "http://127.0.0.1:${server.localPort}/"

    /** The sign-in attempt this listener answers for, once its browser is opened. */
    @Volatile var attempt: ULong? = null

    /**
     * Waits on a thread of its own for the sign-in's answer and hands [received] the URL it came
     * to; requests that are no answer (a browser asking for an icon) are refused and waited past.
     * Nothing is handed on once [close] has run.
     */
    fun listen(received: (String) -> Unit) {
        Thread({
            while (!server.isClosed) {
                val target = try {
                    server.accept().use { answer(it) }
                } catch (_: IOException) {
                    // Closed under the wait, or one request that broke off.
                    if (server.isClosed) return@Thread else continue
                }
                if (target != null) {
                    close()
                    received("http://127.0.0.1:${server.localPort}$target")
                    return@Thread
                }
            }
        }, "zoom-sign-in").apply { isDaemon = true }.start()
    }

    /** Answers one request: the target when it is the sign-in's answer, else null. */
    private fun answer(socket: Socket): String? {
        socket.soTimeout = READ_TIMEOUT_MS
        val line = socket.getInputStream().bufferedReader(Charsets.US_ASCII).readLine().orEmpty()
        val target = requestTarget(line)?.takeIf(isCallback)
        val out = socket.getOutputStream()
        if (target == null) {
            out.write("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
        } else {
            out.write(
                ("HTTP/1.1 302 Found\r\nLocation: $returnTo\r\nContent-Length: 0\r\n" +
                    "Cache-Control: no-store\r\nConnection: close\r\n\r\n").toByteArray(),
            )
        }
        out.flush()
        return target
    }

    override fun close() {
        runCatching { server.close() }
    }

    companion object {
        private const val READ_TIMEOUT_MS = 5_000

        /** The host on this app's scheme the Custom Tab is sent to once the answer arrived. */
        const val RETURN_HOST = "zoom-signed-in"

        /** A listener on an ephemeral port of 127.0.0.1, never another interface. */
        fun bind(appScheme: String, isCallback: (String) -> Boolean): ZoomLoopback =
            ZoomLoopback(
                ServerSocket(0, 1, InetAddress.getByName("127.0.0.1")),
                "$appScheme://$RETURN_HOST",
                isCallback,
            )

        /** The target of a `GET <target> HTTP/x` request line on a path, else null. */
        internal fun requestTarget(line: String): String? {
            val parts = line.split(' ')
            if (parts.size != 3 || parts[0] != "GET" || !parts[2].startsWith("HTTP/")) return null
            return parts[1].takeIf { it.startsWith("/") }
        }
    }
}
