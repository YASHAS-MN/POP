package io.github.yashasmn.pop

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings
import android.webkit.CookieManager
import java.io.File
import java.net.URL
import javax.net.ssl.HttpsURLConnection

/** On-demand only. TLS, same-origin cookies, package identity and signer all checked. */
internal class Updates(private val activity: Activity) {
    private var busy = false
    private val apk get() = File(activity.cacheDir, "pop-update.apk")
    private fun message(text: String) {
        if (!activity.isFinishing && !activity.isDestroyed)
            AlertDialog.Builder(activity).setTitle("POP updates").setMessage(text).setPositiveButton("OK", null).show()
    }

    @Suppress("DEPRECATION")
    fun check(origin: String) {
        if (busy) return
        val cookie = CookieManager.getInstance().getCookie(origin + "/")
        if (cookie.isNullOrBlank()) return message("Pair with your PC first.")
        busy = true
        val staged = File(activity.cacheDir, "pop-update-staged.apk")
        Thread {
            var result = "Could not check for an update. Check PC connectivity and its trusted CA."
            var ready = false
            try {
                val connection = URL(origin + "/api/android/update").openConnection() as HttpsURLConnection
                try {
                    connection.instanceFollowRedirects = false
                    connection.connectTimeout = 5000
                    connection.readTimeout = 5000
                    connection.setRequestProperty("Cookie", cookie)
                    when (connection.responseCode) {
                        404 -> result = "No APK update has been staged on your PC."
                        401 -> result = "Pair with your PC first."
                        200 -> {
                            require(connection.contentType?.substringBefore(';') == "application/vnd.android.package-archive")
                            val limit = 2 * 1024 * 1024
                            require(connection.contentLength in -1..limit)
                            var count = 0
                            connection.inputStream.use { input ->
                                staged.outputStream().use { output ->
                                    val buffer = ByteArray(8192)
                                    while (true) {
                                        val n = input.read(buffer)
                                        if (n < 0) break
                                        count += n
                                        require(count <= limit)
                                        output.write(buffer, 0, n)
                                    }
                                }
                            }
                            val pm = activity.packageManager
                            val installed = pm.getPackageInfo(activity.packageName, PackageManager.GET_SIGNATURES)
                            val candidate = pm.getPackageArchiveInfo(staged.absolutePath, PackageManager.GET_SIGNATURES)
                                ?: error("Invalid APK")
                            val old = installed.signatures?.map { it.toCharsString() }?.toSet().orEmpty()
                            val next = candidate.signatures?.map { it.toCharsString() }?.toSet().orEmpty()
                            if (candidate.packageName != activity.packageName || old.isEmpty() || old != next) {
                                result = "Update rejected: package or signing identity differs."
                            } else if (candidate.versionCode <= installed.versionCode) {
                                result = "You already have this version or a newer one."
                            } else {
                                require(staged.renameTo(apk))
                                ready = true
                                result = "Install POP ${candidate.versionName}? Android will ask you to confirm."
                            }
                        }
                        else -> result = "PC rejected the update request."
                    }
                } finally { connection.disconnect() }
            } catch (_: Exception) {
                // Never log URLs, cookies or certificate errors with sensitive details.
            } finally { staged.delete() }
            activity.runOnUiThread {
                busy = false
                if (!activity.isFinishing && !activity.isDestroyed) {
                    if (ready) AlertDialog.Builder(activity).setTitle("POP updates")
                        .setMessage(result).setNegativeButton("Cancel", null)
                        .setPositiveButton("Install") { _, _ -> install() }.show()
                    else message(result)
                }
            }
        }.start()
    }

    private fun install() {
        if (!activity.packageManager.canRequestPackageInstalls()) {
            AlertDialog.Builder(activity).setTitle("Allow POP updates")
                .setMessage("Android requires permission to install apps from POP. Enable it, return to POP and check again.")
                .setNegativeButton("Cancel", null)
                .setPositiveButton("Settings") { _, _ ->
                    activity.startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:" + activity.packageName)))
                }.show()
            return
        }
        try {
            val uri = Uri.parse("content://" + activity.packageName + ".updates/update.apk")
            val intent = Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/vnd.android.package-archive")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            activity.startActivity(intent)
        } catch (_: Exception) { message("Android could not open the system installer.") }
    }
}
