package com.sergiogimenez.crowmd

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.os.CancellationSignal
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.print.PageRange
import android.print.PrintAttributes
import android.print.PrintDocumentAdapter
import android.print.PrintManager
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.InputMethodManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.core.net.toUri
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.webkit.WebViewAssetLoader
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import org.json.JSONObject
import org.json.JSONTokener

private const val ORIGIN = "https://${WebViewAssetLoader.DEFAULT_DOMAIN}"

/** Where the page finds the files of a tab's folder. */
fun docUrl(tab: Int, dir: String) = "$ORIGIN/doc/$tab/" + if (dir.isEmpty()) "" else Paths.encode(dir) + "/"

/** Opens a picture or video a note links to: tab id, path in its folder. */
typealias Media = (Int, String) -> WebResourceResponse?

/**
 * The WebView with the editor and the preview (android/web). It only ever
 * shows the app's own page: everything else is refused, and links come back
 * as messages.
 */
@SuppressLint("SetJavaScriptEnabled")
class Page(
    context: Context,
    media: Media,
    private val onMessage: (JSONObject) -> Unit,
    private val onGone: () -> Unit,
) {
    val view: WebView = webView(context, media)
    private var ready = false
    private val waiting = mutableListOf<() -> Unit>()

    init {
        if (BuildConfig.DEBUG) WebView.setWebContentsDebuggingEnabled(true)
        view.webViewClient = object : Client(view.context, media) {
            override fun onRenderProcessGone(v: WebView, detail: RenderProcessGoneDetail): Boolean {
                onGone()
                return true
            }
        }
        // MainActivity only makes a page once `supported()` has said yes.
        @SuppressLint("RequiresFeature")
        WebViewCompat.addWebMessageListener(view, "crowHost", setOf(ORIGIN)) { _, message, _, isMainFrame, _ ->
            if (!isMainFrame) return@addWebMessageListener
            val json = message.data?.let { runCatching { JSONObject(it) }.getOrNull() } ?: return@addWebMessageListener
            if (json.optString("t") == "ready") {
                ready = true
                waiting.forEach { it() }
                waiting.clear()
            }
            onMessage(json)
        }
        view.loadUrl("$ORIGIN/web/index.html")
    }

    /** Runs `crow.name(args)`, once the page has loaded. */
    fun call(name: String, vararg args: Any?, answer: ((Any?) -> Unit)? = null) {
        if (!ready) {
            waiting += { call(name, *args, answer = answer) }
            return
        }
        val list = args.joinToString(",") { quote(it) }
        view.evaluateJavascript("crow.$name($list)") { result ->
            answer?.invoke(runCatching { JSONTokener(result).nextValue() }.getOrNull()?.takeIf { it != JSONObject.NULL })
        }
    }

    /** Puts the cursor in the note and brings up the keyboard. */
    fun startTyping() {
        view.requestFocus()
        call("focus") {
            view.context.getSystemService(InputMethodManager::class.java).showSoftInput(view, 0)
        }
    }

    fun destroy() = view.destroy()

    private fun quote(value: Any?) = when (value) {
        null -> "null"
        is String -> JSONObject.quote(value)
        else -> value.toString()
    }

    companion object {
        /** Older ones lack `color-mix` and the message channel. */
        fun supported(context: Context): Boolean {
            val version = WebViewCompat.getCurrentWebViewPackage(context)?.versionName?.substringBefore('.')?.toIntOrNull()
            return (version ?: 0) >= 111 && WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)
        }

        private fun webView(context: Context, media: Media) = WebView(context).apply {
            settings.apply {
                javaScriptEnabled = true
                allowFileAccess = false
                allowContentAccess = false
                mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
                setSupportZoom(false)
                // Its own setting is in Preferences; the system's scales the rest.
                textZoom = 100
            }
            // Wrapping its content, the page would measure itself as 0 high.
            layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
            setBackgroundColor(Color.TRANSPARENT)
            overScrollMode = View.OVER_SCROLL_NEVER
            // Compose already makes room for the bars and the keyboard.
            ViewCompat.setOnApplyWindowInsetsListener(this) { _, _ -> WindowInsetsCompat.CONSUMED }
            webViewClient = Client(context, media)
        }

        /** The print dialog reads from the view, so it stays until the dialog is done. */
        @SuppressLint("StaticFieldLeak")
        private var printing: WebView? = null

        private class Job(private val view: WebView, name: String) : PrintDocumentAdapter() {
            private val pages = view.createPrintDocumentAdapter(name)

            override fun onStart() = pages.onStart()

            override fun onLayout(old: PrintAttributes?, new: PrintAttributes?, cancel: CancellationSignal?, done: LayoutResultCallback?, extras: Bundle?) =
                pages.onLayout(old, new, cancel, done, extras)

            override fun onWrite(ranges: Array<out PageRange>?, to: ParcelFileDescriptor?, cancel: CancellationSignal?, done: WriteResultCallback?) =
                pages.onWrite(ranges, to, cancel, done)

            override fun onFinish() {
                pages.onFinish()
                if (printing === view) printing = null
                view.destroy()
            }
        }

        /** Prints the page `crow.print()` describes, or saves it as a PDF. */
        fun print(activity: Context, media: Media, title: String, what: JSONObject) {
            val view = webView(activity, media)
            printing = view
            val handler = Handler(Looper.getMainLooper())
            var tries = 0
            fun step(script: String, next: () -> Unit) {
                view.evaluateJavascript(script) { result ->
                    // Diagrams and pictures get ten seconds to arrive.
                    if (result == "true" || ++tries > 100) next() else handler.postDelayed({ step(script, next) }, 100)
                }
            }
            step("!!(window.crowmd && window.MathJax && MathJax.tex2svg)") {
                view.evaluateJavascript(
                    "crowmd.setTheme(${what.getJSONObject("theme")});" +
                        "crowmd.setBase(${JSONObject.quote(what.getString("base"))});" +
                        "crowmd.update(${JSONObject.quote(what.getString("html"))});" +
                        "document.querySelectorAll('img').forEach((i) => { i.loading = 'eager'; });",
                    null,
                )
                step(
                    "!document.querySelector('.mermaid-block.pending') && [...document.images].every((i) => i.complete) && document.fonts.status === 'loaded'",
                ) {
                    val job = title.substringBeforeLast('.')
                    activity.getSystemService(PrintManager::class.java)
                        .print(job, Job(view, job), PrintAttributes.Builder().build())
                }
            }
            view.loadUrl("$ORIGIN/web/preview.html")
        }
    }

    private open class Client(context: Context, media: Media) : WebViewClient() {
        private val assets = WebViewAssetLoader.AssetsPathHandler(context)
        private val loader = WebViewAssetLoader.Builder()
            .addPathHandler("/web/") { path -> assets.handle("web/$path") }
            .addPathHandler("/doc/") { path ->
                val tab = path.substringBefore('/').toIntOrNull()
                val file = path.substringAfter('/', "")
                (if (tab == null || file.isEmpty()) null else media(tab, file)) ?: missing()
            }
            .build()

        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? =
            loader.shouldInterceptRequest(request.url)

        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = !isOurs(request.url)

        private fun isOurs(url: Uri) = "${url.scheme}://${url.host}" == ORIGIN && url.path.orEmpty().startsWith("/web/")

        private fun missing() = WebResourceResponse("text/plain", null, 404, "Not Found", emptyMap(), "".byteInputStream())
    }
}

/** Schemes that a link in a note may hand to other apps. */
fun externalLink(url: String): Uri? =
    url.toUri().takeIf { it.scheme?.lowercase() in setOf("http", "https", "mailto", "tel", "sms", "geo") }
