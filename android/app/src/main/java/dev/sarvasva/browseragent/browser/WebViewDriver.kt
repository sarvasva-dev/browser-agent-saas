package dev.sarvasva.browseragent.browser

import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.SystemClock
import android.util.Base64
import android.view.KeyEvent
import android.view.MotionEvent
import android.webkit.WebView
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import dev.sarvasva.browseragent.core.Action
import dev.sarvasva.browseragent.core.ApprovalDecision
import dev.sarvasva.browseragent.core.ApprovalRequest
import dev.sarvasva.browseragent.core.DomSnapshot
import dev.sarvasva.browseragent.core.Driver
import dev.sarvasva.browseragent.core.LocalOcr
import dev.sarvasva.browseragent.core.ScrollDir
import dev.sarvasva.browseragent.core.Screenshot
import dev.sarvasva.browseragent.core.SessionStatus
import dev.sarvasva.browseragent.core.StepResult
import dev.sarvasva.browseragent.core.WordBox
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

/** UI callbacks the driver needs (implemented by MainActivity). */
interface AgentUi {
    suspend fun approval(req: ApprovalRequest): ApprovalDecision
    suspend fun ask(question: String): String
    fun status(status: SessionStatus, message: String, step: Int, maxSteps: Int)
    fun log(seq: Int, text: String, state: String)
}

/**
 * Drives the app's own WebView: DOM snapshot via injected JS (same script as
 * the extension), real touch/key events via dispatchTouchEvent/KeyEvent,
 * screenshots via View.draw. Password/OTP/card values are redacted inside the
 * page before anything is returned.
 */
class WebViewDriver(
    private val web: WebView,
    private val injectedJs: String,
    private val ui: AgentUi,
) : Driver {

    private suspend fun eval(expr: String): String = withContext(Dispatchers.Main) {
        suspendCancellableCoroutine { cont ->
            // Re-inject on every call (cheap no-op when already installed; pages navigate).
            web.evaluateJavascript("$injectedJs\n;(function(){try{return JSON.stringify($expr)}catch(e){return JSON.stringify({__error:String(e)})}})()") { raw ->
                // evaluateJavascript returns a JSON-encoded JS value; ours is a string.
                val s = try { if (raw == null || raw == "null") "null" else JSONArray("[$raw]").getString(0) } catch (_: Exception) { "null" }
                if (cont.isActive) cont.resume(s)
            }
        }
    }

    private suspend fun evalObj(expr: String): JSONObject? = eval(expr).let {
        try { JSONObject(it).takeUnless { o -> o.has("__error") } } catch (_: Exception) { null }
    }

    private fun q(s: String) = JSONObject.quote(s)

    private suspend fun waitForLoad(timeoutMs: Long = 15_000) {
        val t0 = SystemClock.uptimeMillis()
        delay(250)
        while (SystemClock.uptimeMillis() - t0 < timeoutMs) {
            val p = withContext(Dispatchers.Main) { web.progress }
            if (p >= 100) return
            delay(200)
        }
    }

    override suspend fun observeDom(): DomSnapshot {
        waitForLoad(10_000)
        val url = withContext(Dispatchers.Main) { web.url.orEmpty() }
        if (url.isEmpty() || url.startsWith("about:")) {
            return DomSnapshot(url = url, text = "(blank page — navigate to a website)")
        }
        val o = evalObj("window.__ba.snapshot({maxElements:250,maxText:3000})")
            ?: return DomSnapshot(url = url, text = "(page content not accessible yet)")
        return DomSnapshot.fromJson(o)
    }

    override suspend fun observeVision(): Screenshot = withContext(Dispatchers.Main) {
        val w = web.width.coerceAtLeast(1)
        val h = web.height.coerceAtLeast(1)
        val full = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        web.draw(Canvas(full))
        val scale = minOf(1f, 1280f / w)
        val bmp = if (scale < 1f) Bitmap.createScaledBitmap(full, (w * scale).toInt(), (h * scale).toInt(), true) else full
        val cssWidth = evalObj("({w: innerWidth})")?.optDouble("w", 0.0)?.takeIf { it > 0 } ?: (w / web.resources.displayMetrics.density).toDouble()
        val bytes = withContext(Dispatchers.Default) {
            ByteArrayOutputStream().also { bmp.compress(Bitmap.CompressFormat.JPEG, 70, it) }.toByteArray()
        }
        val shot = Screenshot(Base64.encodeToString(bytes, Base64.NO_WRAP), "image/jpeg", bmp.width, bmp.height, bmp.width / cssWidth)
        if (bmp !== full) full.recycle()
        shot
    }

    /** CSS px (viewport) -> WebView px. */
    private suspend fun cssToView(x: Double, y: Double): Pair<Float, Float> {
        val iw = evalObj("({w: innerWidth})")?.optDouble("w", 0.0) ?: 0.0
        val k = withContext(Dispatchers.Main) {
            if (iw > 0) web.width / iw else web.resources.displayMetrics.density.toDouble()
        }
        return (x * k).toFloat() to (y * k).toFloat()
    }

    private suspend fun tap(px: Float, py: Float) = withContext(Dispatchers.Main) {
        val down = SystemClock.uptimeMillis()
        val ev1 = MotionEvent.obtain(down, down, MotionEvent.ACTION_DOWN, px, py, 0)
        web.dispatchTouchEvent(ev1); ev1.recycle()
        delay(60)
        val ev2 = MotionEvent.obtain(down, SystemClock.uptimeMillis(), MotionEvent.ACTION_UP, px, py, 0)
        web.dispatchTouchEvent(ev2); ev2.recycle()
    }

    private suspend fun key(name: String) = withContext(Dispatchers.Main) {
        val code = when (name.lowercase()) {
            "enter" -> KeyEvent.KEYCODE_ENTER; "tab" -> KeyEvent.KEYCODE_TAB; "escape" -> KeyEvent.KEYCODE_ESCAPE
            "backspace" -> KeyEvent.KEYCODE_DEL; "arrowdown" -> KeyEvent.KEYCODE_DPAD_DOWN; "arrowup" -> KeyEvent.KEYCODE_DPAD_UP
            "arrowleft" -> KeyEvent.KEYCODE_DPAD_LEFT; "arrowright" -> KeyEvent.KEYCODE_DPAD_RIGHT
            "space" -> KeyEvent.KEYCODE_SPACE; "pagedown" -> KeyEvent.KEYCODE_PAGE_DOWN; "pageup" -> KeyEvent.KEYCODE_PAGE_UP
            else -> null
        }
        if (code != null) {
            web.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, code))
            web.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_UP, code))
        }
        code != null
    }

    override suspend fun act(stepId: String, seq: Int, action: Action, description: String): StepResult = try {
        withTimeout(60_000) { doAct(action) }
    } catch (e: kotlinx.coroutines.TimeoutCancellationException) {
        StepResult(false, "timeout")
    }

    private suspend fun doAct(a: Action): StepResult {
        val before = withContext(Dispatchers.Main) { web.url }
        var res = StepResult(true)
        when (a) {
            is Action.Click -> {
                val loc = evalObj("window.__ba.locate(${q(a.ref)})")
                if (loc == null || !loc.optBoolean("found")) return StepResult(false, "element not found (page changed?)")
                delay(120) // after scrollIntoView
                if (loc.optBoolean("covered")) {
                    eval("window.__ba.jsClick(${q(a.ref)})")
                    res = StepResult(true, "element was covered; used JS click")
                } else {
                    val (px, py) = cssToView(loc.optDouble("x"), loc.optDouble("y"))
                    tap(px, py)
                }
            }
            is Action.Type -> {
                val loc = evalObj("window.__ba.locate(${q(a.ref)})")
                if (loc == null || !loc.optBoolean("found")) return StepResult(false, "element not found")
                if (!loc.optBoolean("covered")) {
                    val (px, py) = cssToView(loc.optDouble("x"), loc.optDouble("y"))
                    tap(px, py)
                    delay(150)
                }
                eval("window.__ba.setValue(${q(a.ref)}, ${q(a.text)})")
                if (a.submit) {
                    if (!key("enter")) eval("(document.activeElement && document.activeElement.form && document.activeElement.form.requestSubmit && document.activeElement.form.requestSubmit(), true)")
                }
            }
            is Action.Select -> {
                val r = evalObj("window.__ba.selectOption(${q(a.ref)}, ${q(a.value)})")
                res = StepResult(r?.optBoolean("ok") == true, r?.optString("detail"))
            }
            is Action.Scroll -> {
                val moved = eval("window.__ba.scroll(${q(if (a.dir == ScrollDir.UP) "up" else "down")}, ${a.ref?.let { q(it) } ?: "undefined"})")
                if (moved != "true") res = StepResult(true, "page did not scroll (already at the end?)")
            }
            is Action.Navigate -> {
                withContext(Dispatchers.Main) { web.loadUrl(a.url) }
                waitForLoad()
            }
            is Action.VisionClick -> {
                val (px, py) = cssToView(a.x, a.y)
                tap(px, py)
            }
            is Action.Key -> {
                if (!key(a.key)) eval("(function(){var el=document.activeElement||document.body;['keydown','keyup'].forEach(function(t){el.dispatchEvent(new KeyboardEvent(t,{key:${q(a.key)},bubbles:true}))});return true})()")
            }
            Action.Back -> {
                val went = withContext(Dispatchers.Main) { if (web.canGoBack()) { web.goBack(); true } else false }
                if (went) waitForLoad() else res = StepResult(false, "no history")
            }
            is Action.Wait -> delay(minOf(a.ms, 10_000))
        }
        if (res.ok && (a is Action.Click || a is Action.Type || a is Action.VisionClick || a is Action.Key)) {
            delay(500)
            val after = withContext(Dispatchers.Main) { web.url }
            if (after != before) waitForLoad()
        }
        return res
    }

    override suspend fun requestApproval(req: ApprovalRequest) = ui.approval(req)
    override suspend fun askUser(question: String) = ui.ask(question)
    override fun status(status: SessionStatus, message: String, step: Int, maxSteps: Int) = ui.status(status, message, step, maxSteps)
    override fun log(seq: Int, text: String, state: String) = ui.log(seq, text, state)
}

/** C1 on the phone: bundled ML Kit text recognition (offline, on-device). */
class MlKitOcr : LocalOcr {
    private val recognizer by lazy { TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS) }

    override suspend fun ocr(shot: Screenshot): List<WordBox> {
        val bytes = Base64.decode(shot.base64, Base64.DEFAULT)
        val bmp = android.graphics.BitmapFactory.decodeByteArray(bytes, 0, bytes.size) ?: return emptyList()
        return suspendCancellableCoroutine { cont ->
            recognizer.process(InputImage.fromBitmap(bmp, 0))
                .addOnSuccessListener { text ->
                    val out = mutableListOf<WordBox>()
                    for (block in text.textBlocks) for (line in block.lines) {
                        line.boundingBox?.let { b -> out += WordBox(line.text, b.left.toDouble(), b.top.toDouble(), b.right.toDouble(), b.bottom.toDouble(), (line.confidence.takeIf { it > 0f } ?: 0.9f).toDouble()) }
                        if (line.elements.size > 1) for (el in line.elements) el.boundingBox?.let { b ->
                            out += WordBox(el.text, b.left.toDouble(), b.top.toDouble(), b.right.toDouble(), b.bottom.toDouble(), (el.confidence.takeIf { it > 0f } ?: 0.9f).toDouble())
                        }
                    }
                    if (cont.isActive) cont.resume(out)
                }
                .addOnFailureListener { e -> if (cont.isActive) cont.resumeWithException(e) }
        }
    }
}
