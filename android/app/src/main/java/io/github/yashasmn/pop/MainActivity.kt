package io.github.yashasmn.pop

import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.graphics.Color
import android.net.ConnectivityManager
import android.net.Network
import android.net.LinkProperties
import android.net.http.SslError
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.view.Gravity
import android.view.inputmethod.EditorInfo
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.SslErrorHandler
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import java.io.ByteArrayInputStream

/** A single native window around the existing POP HTTPS interface. */
class MainActivity : Activity() {
    private lateinit var root: FrameLayout
    private lateinit var web: WebView
    private lateinit var offline: LinearLayout
    private lateinit var message: TextView
    private var dialog: AlertDialog? = null
    @Volatile private var server: ServerAddress? = null
    private var failed = false
    private var resumed = false
    private val handler = Handler(Looper.getMainLooper())
    private var retryCount = 0
    private var callbackRegistered = false
    private val connectivity by lazy { getSystemService(CONNECTIVITY_SERVICE) as ConnectivityManager }
    private val retry = Runnable {
        if (resumed && failed && dialog?.isShowing != true)
            server?.let { connect(it, resetRetries = false) }
    }
    private val networkChanged = Runnable {
        if (resumed && dialog?.isShowing != true) {
            retryCount = 0
            if (failed) {
                handler.removeCallbacks(retry)
                retry.run()
            } else lifecycle("pop-native-network")
        }
    }
    private val networkCallback = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) = networkEvent()
        override fun onLinkPropertiesChanged(network: Network, linkProperties: LinkProperties) = networkEvent()
    }
    private fun networkEvent() {
        handler.removeCallbacks(networkChanged)
        handler.postDelayed(networkChanged, 500)
    }
    private fun scheduleRetry() {
        handler.removeCallbacks(retry)
        if (resumed && server != null && retryCount < 3) {
            handler.postDelayed(retry, 2000L shl retryCount)
            retryCount++
        }
    }
    private val updates by lazy { Updates(this) }
    private val preferences by lazy { getSharedPreferences("pop_connection", MODE_PRIVATE) }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        if (Build.VERSION.SDK_INT >= 28) {
            val attrs = window.attributes
            attrs.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            window.attributes = attrs
        }

        root = FrameLayout(this).apply { setBackgroundColor(Color.BLACK) }
        setContentView(root)
        configureInsets()
        makeWebView()
        makeOfflinePanel()
        immersive()

        // Restore only the origin; the secret pairing ticket is never saved by the wrapper.
        val saved = preferences.getString("origin", null)?.let(ServerAddress::parse)
        if (saved == null) {
            showUnavailable("Connect to your PC to start.")
            connectionDialog()
        } else connect(saved)
    }

    @Suppress("DEPRECATION")
    private fun configureInsets() {
        if (Build.VERSION.SDK_INT >= 30) {
            window.setDecorFitsSystemWindows(false)
        }
        root.setOnApplyWindowInsetsListener { view, insets ->
            if (Build.VERSION.SDK_INT >= 30) {
                val cutout = insets.getInsetsIgnoringVisibility(WindowInsets.Type.displayCutout())
                val ime = insets.getInsets(WindowInsets.Type.ime())
                view.setPadding(cutout.left, cutout.top, cutout.right, maxOf(cutout.bottom, ime.bottom))
                WindowInsets.CONSUMED
            } else {
                if (Build.VERSION.SDK_INT >= 28) {
                    val cutout = insets.displayCutout
                    view.setPadding(cutout?.safeInsetLeft ?: 0, cutout?.safeInsetTop ?: 0,
                        cutout?.safeInsetRight ?: 0, cutout?.safeInsetBottom ?: 0)
                }
                insets.consumeSystemWindowInsets()
            }
        }
        root.requestApplyInsets()
    }

    @Suppress("DEPRECATION")
    private fun immersive() {
        if (Build.VERSION.SDK_INT >= 30) {
            window.insetsController?.apply {
                systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                hide(WindowInsets.Type.systemBars())
            }
        } else {
            window.decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY or
                View.SYSTEM_UI_FLAG_FULLSCREEN or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or
                View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    @Suppress("DEPRECATION")
    private fun makeWebView() {
        WebView.setWebContentsDebuggingEnabled(false)
        web = WebView(this).apply {
            setBackgroundColor(Color.BLACK)
            isHorizontalScrollBarEnabled = false
            isVerticalScrollBarEnabled = false
            overScrollMode = View.OVER_SCROLL_NEVER
            settings.apply {
                javaScriptEnabled = true // the configured POP frontend, not arbitrary browsing
                domStorageEnabled = true
                allowFileAccess = false
                allowContentAccess = false
                allowFileAccessFromFileURLs = false
                allowUniversalAccessFromFileURLs = false
                mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
                javaScriptCanOpenWindowsAutomatically = false
                setSupportMultipleWindows(false)
                setGeolocationEnabled(false)
                userAgentString += " POPAndroid/1.0-rc4"
                cacheMode = WebSettings.LOAD_DEFAULT
            }
            CookieManager.getInstance().setAcceptCookie(true)
            CookieManager.getInstance().setAcceptThirdPartyCookies(this, false)
            webViewClient = object : WebViewClient() {
                override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean =
                    server?.permits(request.url.toString()) != true

                override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
                    if (server?.permits(request.url.toString()) == true) return null
                    return WebResourceResponse("text/plain", "UTF-8", 403, "Blocked",
                        emptyMap(), ByteArrayInputStream(ByteArray(0)))
                }

                override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: SslError) {
                    handler.cancel()
                    if (server?.permits(error.url ?: "") == true)
                        showUnavailable("TLS certificate rejected. Verify and install your PC's POP CA, then retry.")
                }

                override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
                    if (request.isForMainFrame && server?.permits(request.url.toString()) == true) {
                        val detail = if (error.errorCode == ERROR_FAILED_SSL_HANDSHAKE)
                            "TLS certificate rejected. Check the POP CA and server address."
                        else "PC unavailable. Check Wi-Fi, the address and the POP service."
                        showUnavailable(detail)
                    }
                }

                override fun onReceivedHttpError(view: WebView, request: WebResourceRequest, response: WebResourceResponse) {
                    if (request.isForMainFrame && server?.permits(request.url.toString()) == true)
                        showUnavailable("POP server rejected the page (HTTP ${response.statusCode}). Check the address.")
                }

                override fun onPageFinished(view: WebView, url: String) {
                    if (server?.permits(url) == true && !failed) {
                        retryCount = 0
                        handler.removeCallbacks(retry)
                        CookieManager.getInstance().flush()
                        view.clearHistory()
                        if (resumed) lifecycle("pop-native-resume") else lifecycle("pop-native-pause")
                    }
                }

                override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                    root.removeView(view)
                    view.destroy()
                    makeWebView()
                    showUnavailable("The display renderer stopped. Retry to reconnect.")
                    return true
                }
            }
        }
        root.addView(web, 0, FrameLayout.LayoutParams(-1, -1))
    }

    private fun makeOfflinePanel() {
        offline = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setPadding(24, 12, 24, 12)
            setBackgroundColor(Color.BLACK)
        }
        message = TextView(this).apply {
            textSize = 17f
            setTextColor(0xffe4ceff.toInt())
            gravity = Gravity.CENTER
        }
        offline.addView(message, LinearLayout.LayoutParams(-1, -2))
        val buttons = LinearLayout(this).apply { gravity = Gravity.CENTER }
        buttons.addView(Button(this).apply {
            text = "Retry"
            setOnClickListener { server?.let { connect(it.copy(ticket = null)) } ?: connectionDialog() }
        })
        buttons.addView(Button(this).apply {
            text = "Server address"
            setOnClickListener { connectionDialog() }
        })
        offline.addView(buttons)
        root.addView(offline, FrameLayout.LayoutParams(-1, -1))
        offline.visibility = View.GONE
    }

    private fun showUnavailable(text: String) {
        val wasFailed = failed
        failed = true
        message.text = text
        offline.visibility = View.VISIBLE
        web.visibility = View.INVISIBLE
        // On a failed load, never leave controls from the previous page exposed.
        web.stopLoading()
        lifecycle("pop-native-pause")
        if (!wasFailed) scheduleRetry()
    }

    private fun connect(address: ServerAddress, resetRetries: Boolean = true) {
        handler.removeCallbacks(retry)
        if (resetRetries) retryCount = 0
        // Clear the previous page before changing allowed origins; never store the ticket.
        lifecycle("pop-native-pause")
        web.stopLoading()
        server = address.copy(ticket = null)
        preferences.edit().putString("origin", address.origin).apply()
        failed = false
        offline.visibility = View.GONE
        web.visibility = View.VISIBLE
        web.loadUrl(address.url)
        immersive()
    }

    private fun connectionDialog() {
        if (dialog?.isShowing == true || isFinishing) return
        val edit = EditText(this).apply {
            hint = "https://pc.local:8733/"
            setText(server?.origin.orEmpty())
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI or
                InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
            imeOptions = EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
            isSaveEnabled = false
            isSingleLine = true
            selectAll()
        }
        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(32, 8, 32, 0)
            addView(TextView(this@MainActivity).apply {
                text = "Enter your PC address, then use its 8-digit pairing code. Full pairing links also work."
            })
            addView(edit)
            addView(Button(this@MainActivity).apply {
                text = "Check for updates"
                setOnClickListener {
                    dialog?.dismiss()
                    server?.let { updates.check(it.origin) }
                }
            })
        }
        val d = AlertDialog.Builder(this).setTitle("POP 1.0.0-rc.4")
            .setView(content)
            .setPositiveButton("Connect", null)
            .setNegativeButton("Cancel", null)
            .setNeutralButton("Exit POP") { _, _ -> finish() }
            .create()
        dialog = d
        d.setOnDismissListener { dialog = null; immersive() }
        d.show()
        d.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener {
            val address = ServerAddress.parse(edit.text.toString())
            if (address == null) edit.error = "Use a private IPv4 or .local/.lan/.home.arpa HTTPS address."
            else {
                edit.text.clear()
                d.dismiss()
                connect(address)
            }
        }
        d.window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN)
    }

    private fun lifecycle(name: String) {
        // Fixed event names only. Never interpolate a user address or pairing token into Javascript.
        if (::web.isInitialized && server?.permits(web.url.orEmpty()) == true) {
            val script = if (name == "pop-native-pause")
                "window.dispatchEvent(new Event('pop-native-pause'))"
            else if (name == "pop-native-network")
                "window.dispatchEvent(new Event('pop-native-network'))"
            else "window.dispatchEvent(new Event('pop-native-resume'))"
            web.evaluateJavascript(script, null)
        }
    }

    override fun onResume() {
        super.onResume()
        resumed = true
        web.resumeTimers()
        web.onResume()
        immersive()
        lifecycle("pop-native-resume")
        if (!callbackRegistered) {
            connectivity.registerDefaultNetworkCallback(networkCallback)
            callbackRegistered = true
        }
        if (failed) { retryCount = 0; scheduleRetry() }
    }

    override fun onPause() {
        resumed = false
        if (callbackRegistered) {
            connectivity.unregisterNetworkCallback(networkCallback)
            callbackRegistered = false
        }
        handler.removeCallbacks(networkChanged)
        handler.removeCallbacks(retry)
        lifecycle("pop-native-pause")
        web.onPause()
        web.pauseTimers()
        CookieManager.getInstance().flush()
        super.onPause()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus && dialog?.isShowing != true) immersive()
    }

    @Deprecated("Legacy back is intentional on Android 8+; the connection sheet is the only native navigation.")
    override fun onBackPressed() {
        if (failed || server?.permits(web.url.orEmpty()) != true) return connectionDialog()
        web.evaluateJavascript(
            "(function(){var y=document.getElementById('year-dialog');if(y&&y.open){y.close();return true;}var el=document.getElementById('power-menu');" +
                "if(el&&el.open){document.getElementById('power-cancel').click();return true;}return false;})()"
        ) { result -> if (result != "true") connectionDialog() }
    }

    override fun onDestroy() {
        handler.removeCallbacksAndMessages(null)
        dialog?.dismiss()
        lifecycle("pop-native-pause")
        CookieManager.getInstance().flush()
        root.removeView(web)
        web.destroy()
        super.onDestroy()
    }
}
