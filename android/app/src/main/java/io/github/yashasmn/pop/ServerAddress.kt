package io.github.yashasmn.pop

import java.net.URI
import java.util.Locale

/** Parse explicit, local HTTPS endpoints; never persist a pairing fragment. */
internal data class ServerAddress(val origin: String, val ticket: String?) {
    val url: String get() = origin + "/" + (ticket?.let { "#$it" } ?: "")

    /** The WebView may load only this configured HTTPS origin. */
    fun permits(raw: String): Boolean {
        val uri = runCatching { URI(raw) }.getOrNull() ?: return false
        val endpoint = runCatching { URI(origin) }.getOrNull() ?: return false
        return uri.scheme.equals("https", true) && uri.rawUserInfo == null &&
            uri.host.equals(endpoint.host, true) &&
            (if (uri.port == -1) 443 else uri.port) == endpoint.port
    }

    companion object {
        private val ticketPattern = Regex("[0-9a-fA-F]{64}")
        private val label = Regex("[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?")
        private val number = Regex("0|[1-9][0-9]{0,2}")

        fun parse(raw: String): ServerAddress? {
            val value = raw.trim()
            if (value.isEmpty() || value.any { it.isWhitespace() || it.isISOControl() }) return null
            val uri = runCatching {
                URI(if (value.contains("://")) value else "https://$value")
            }.getOrNull() ?: return null
            if (!uri.scheme.equals("https", true) || uri.rawUserInfo != null ||
                uri.rawQuery != null || uri.rawPath !in listOf("", "/")) return null
            val host = uri.host?.lowercase(Locale.ROOT) ?: return null
            if (!localHost(host)) return null
            val port = if (uri.port == -1) 8733 else uri.port
            if (port !in 1024..65535) return null
            val ticket = uri.rawFragment
            if (ticket != null && !ticketPattern.matches(ticket)) return null
            return ServerAddress("https://$host:$port", ticket)
        }

        private fun localHost(host: String): Boolean {
            val parts = host.split('.')
            if (parts.size == 4 && parts.all { number.matches(it) }) {
                val a = parts.map { it.toInt() }
                if (a.any { it !in 0..255 }) return false
                return a[0] == 10 || (a[0] == 172 && a[1] in 16..31) ||
                    (a[0] == 192 && a[1] == 168) || (a[0] == 169 && a[1] == 254)
            }
            return host.length <= 253 && parts.all { label.matches(it) } &&
                listOf(".local", ".lan", ".home.arpa").any { host.endsWith(it) }
        }
    }
}
