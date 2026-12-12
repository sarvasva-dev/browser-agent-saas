package dev.sarvasva.browseragent.core

import org.json.JSONArray
import org.json.JSONObject

// Same contract as backend/crates/agent-core/src/protocol.rs (Part 3 §6).

data class DomElement(
    val ref: String,
    val role: String = "",
    val name: String = "",
    val tag: String = "",
    val inputType: String? = null,
    var value: String? = null,
    val placeholder: String? = null,
    val href: String? = null,
    val checked: Boolean = false,
    val disabled: Boolean = false,
    val inView: Boolean = true,
    val bbox: DoubleArray = DoubleArray(4),
    val options: List<String>? = null,
)

data class Viewport(
    val width: Double = 0.0,
    val height: Double = 0.0,
    val dpr: Double = 1.0,
    val scrollY: Double = 0.0,
    val scrollHeight: Double = 0.0,
)

data class DomSnapshot(
    val url: String,
    val title: String = "",
    val viewport: Viewport = Viewport(),
    val elements: List<DomElement> = emptyList(),
    var text: String = "",
    val sensitivePage: Boolean = false,
) {
    fun find(ref: String) = elements.firstOrNull { it.ref == ref }
    val host: String get() = hostOf(url)

    companion object {
        fun fromJson(o: JSONObject): DomSnapshot {
            val vp = o.optJSONObject("viewport") ?: JSONObject()
            val els = o.optJSONArray("elements") ?: JSONArray()
            val list = (0 until els.length()).map { i ->
                val e = els.getJSONObject(i)
                val b = e.optJSONArray("bbox")
                DomElement(
                    ref = e.optString("ref"),
                    role = e.optString("role"),
                    name = e.optString("name"),
                    tag = e.optString("tag"),
                    inputType = e.optStringOrNull("inputType"),
                    value = e.optStringOrNull("value"),
                    placeholder = e.optStringOrNull("placeholder"),
                    href = e.optStringOrNull("href"),
                    checked = e.optBoolean("checked"),
                    disabled = e.optBoolean("disabled"),
                    inView = e.optBoolean("inView", true),
                    bbox = DoubleArray(4) { k -> b?.optDouble(k, 0.0) ?: 0.0 },
                    options = e.optJSONArray("options")?.let { a -> (0 until a.length()).map { a.optString(it) } },
                )
            }
            return DomSnapshot(
                url = o.optString("url"),
                title = o.optString("title"),
                viewport = Viewport(
                    vp.optDouble("width", 0.0), vp.optDouble("height", 0.0), vp.optDouble("dpr", 1.0),
                    vp.optDouble("scrollY", 0.0), vp.optDouble("scrollHeight", 0.0),
                ),
                elements = list,
                text = o.optString("text"),
                sensitivePage = o.optBoolean("sensitivePage"),
            )
        }
    }
}

fun JSONObject.optStringOrNull(k: String): String? =
    if (has(k) && !isNull(k)) optString(k).takeIf { it.isNotEmpty() } else null

fun hostOf(url: String): String {
    val idx = url.indexOf("://")
    if (idx < 0) return ""
    val rest = url.substring(idx + 3)
    val hostPort = rest.split('/', '?', '#').first()
    return hostPort.substringAfterLast('@').substringBefore(':').lowercase()
}

fun String.trunc(max: Int): String = if (length <= max) this else take(max - 1) + "…"

data class Screenshot(val base64: String, val mime: String, val width: Int, val height: Int, val dpr: Double)

data class StepResult(val ok: Boolean, val detail: String? = null)

enum class ScrollDir { UP, DOWN }

sealed class Action {
    data class Click(val ref: String) : Action()
    data class Type(val ref: String, val text: String, val submit: Boolean) : Action()
    data class Select(val ref: String, val value: String) : Action()
    data class Scroll(val dir: ScrollDir, val ref: String?) : Action()
    data class Navigate(val url: String) : Action()
    data class VisionClick(val x: Double, val y: Double) : Action()
    data class Key(val key: String) : Action()
    object Back : Action()
    data class Wait(val ms: Long) : Action()

    val kind: String
        get() = when (this) {
            is Click -> "CLICK"; is Type -> "TYPE"; is Select -> "SELECT"; is Scroll -> "SCROLL"
            is Navigate -> "NAVIGATE"; is VisionClick -> "VISION_CLICK"; is Key -> "KEY"; Back -> "BACK"; is Wait -> "WAIT"
        }

    val targetRef: String?
        get() = when (this) {
            is Click -> ref; is Type -> ref; is Select -> ref; is Scroll -> ref; else -> null
        }

    fun signature(): String = toString()

    fun describe(snap: DomSnapshot?): String {
        fun label(r: String): String {
            val e = snap?.find(r) ?: return r
            val n = e.name.ifEmpty { e.placeholder ?: "" }
            return "\"${n.trunc(60)}\""
        }
        return when (this) {
            is Click -> "Click ${label(ref)}"
            is Type -> "Type \"${text.trunc(40)}\" in ${label(ref)}"
            is Select -> "Select \"$value\" in ${label(ref)}"
            is Scroll -> "Scroll ${dir.name.lowercase()}"
            is Navigate -> "Open $url"
            is VisionClick -> "Tap at (${x.toInt()}, ${y.toInt()})"
            is Key -> "Press $key"
            Back -> "Go back"
            is Wait -> "Wait $ms ms"
        }
    }
}

enum class ApprovalCategory(val rank: Int, val label: String) {
    PAYMENT(4, "💳 Payment karna"),
    DELETE(3, "🗑 Kuch delete karna"),
    SEND(2, "✉ Message bhejna / post karna"),
    SUBMIT(1, "📨 Form submit karna");

    companion object {
        fun parse(s: String?): ApprovalCategory? = values().firstOrNull { it.name.equals(s?.trim(), true) }
    }
}

enum class ApprovalDecision { ONCE, TASK, SITE, ALWAYS, DENY }

enum class SessionStatus { RUNNING, WAITING_APPROVAL, WAITING_USER, DONE, FAILED, STOPPED, TAKEN_OVER }

data class ApprovalRequest(
    val stepId: String,
    val category: ApprovalCategory,
    val host: String,
    val preview: String,
    val action: Action,
)
