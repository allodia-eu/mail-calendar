// Where a Zoom sign-in returns (ZoomLoopback.kt): a listener on 127.0.0.1 alone that hands on the
// one request carrying the sign-in's answer, waits past anything else, sends the browser back to
// the app, and hands on nothing once it is closed.
package eu.allodia.mailcal

import java.net.Socket
import java.net.URI
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ZoomLoopbackTest {
    // The core's test, as `isOauthCallback` answers it: `state` and a `code` or an `error`.
    private fun isCallback(target: String): Boolean {
        val query = target.substringAfter('?', "")
        val names = query.split('&').map { it.substringBefore('=') }
        return "state" in names && ("code" in names || "error" in names)
    }

    private fun get(port: Int, target: String): String = Socket("127.0.0.1", port).use { socket ->
        socket.getOutputStream().write("GET $target HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n".toByteArray())
        socket.getInputStream().bufferedReader().readText()
    }

    @Test
    fun the_answer_is_handed_on_and_the_browser_sent_back_to_the_app() {
        ZoomLoopback.bind("eu.allodia.mailcal", ::isCallback).use { loopback ->
            val redirect = URI(loopback.redirectUri)
            assertEquals("127.0.0.1", redirect.host)
            assertEquals("/", redirect.path)
            val received = LinkedBlockingQueue<String>()
            loopback.listen { received.put(it) }
            val icon = get(redirect.port, "/favicon.ico")
            assertTrue(icon.startsWith("HTTP/1.1 404"))
            val answer = get(redirect.port, "/zoom?code=c0de&state=s7")
            assertTrue(answer.startsWith("HTTP/1.1 302"))
            assertTrue(answer.contains("Location: eu.allodia.mailcal://${ZoomLoopback.RETURN_HOST}\r\n"))
            assertEquals(
                "http://127.0.0.1:${redirect.port}/zoom?code=c0de&state=s7",
                received.poll(5, TimeUnit.SECONDS),
            )
        }
    }

    @Test
    fun a_closed_listener_hands_on_nothing() {
        val loopback = ZoomLoopback.bind("eu.allodia.mailcal", ::isCallback)
        val received = LinkedBlockingQueue<String>()
        loopback.listen { received.put(it) }
        loopback.close()
        assertNull(received.poll(200, TimeUnit.MILLISECONDS))
    }

    @Test
    fun only_a_get_on_a_path_is_a_request_target() {
        assertEquals("/zoom?code=1&state=2", ZoomLoopback.requestTarget("GET /zoom?code=1&state=2 HTTP/1.1"))
        assertNull(ZoomLoopback.requestTarget("POST /zoom HTTP/1.1"))
        assertNull(ZoomLoopback.requestTarget("GET http://elsewhere.example/zoom HTTP/1.1"))
        assertNull(ZoomLoopback.requestTarget(""))
    }
}
