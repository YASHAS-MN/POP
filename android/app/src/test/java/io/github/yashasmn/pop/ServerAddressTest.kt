package io.github.yashasmn.pop

import org.junit.Assert.*
import org.junit.Test

class ServerAddressTest {
    @Test fun acceptsLocalAddressesAndPairingLinks() {
        val token = "a".repeat(64)
        assertEquals("https://pc.local:8733/", ServerAddress.parse("PC.local")!!.url)
        val paired = ServerAddress.parse("https://192.168.1.2:8733/#$token")!!
        assertEquals("https://192.168.1.2:8733", paired.origin)
        assertEquals(token, paired.ticket)
        assertEquals("https://192.168.1.2:8733/#$token", paired.url)
        for (h in listOf("10.0.0.2", "172.16.0.1", "169.254.0.2", "pc.lan", "pc.home.arpa")) {
            assertNotNull(h, ServerAddress.parse(h))
        }
    }

    @Test fun refusesUnsafeOrAmbiguousEndpoints() {
        for (u in listOf("http://pc.local:8733", "https://example.com", "https://8.8.8.8",
            "https://pc.local@evil.com:8733", "https://evil.com@pc.local:8733",
            "https://pc.local:8733/other", "https://pc.local/?x=1",
            "https://pc.local/#bad", "https://pc.local:443", "https://pc.local:65536",
            "https://pc.local.evil.com", "https://127.0.0.1:8733", "192.168.001.1",
            "https://pc.local:8733/\n#bad", "https://pc.local:8733/%2f")) {
            assertNull(u, ServerAddress.parse(u))
        }
    }

    @Test fun restrictsOriginEvenForSubresources() {
        val a = ServerAddress.parse("pc.local")!!
        assertTrue(a.permits("https://pc.local:8733/api/session"))
        assertTrue(a.permits("https://PC.LOCAL:8733/app.css"))
        for (u in listOf("https://pc.local:8734/", "https://pc.local/",
            "http://pc.local:8733/", "https://pc.local:8733@evil.com/",
            "https://evil.com:8733/", "file:///sdcard/a", "content://a/b", "javascript:alert(1)")) {
            assertFalse(u, a.permits(u))
        }
    }
}
