package dev.sarvasva.browseragent.core

import org.json.JSONObject

// Generated from backend/crates/agent-core/src/prompt.rs — keep in sync.

object Prompts {
    val SYSTEM = """You are a careful browser agent. You control a real web browser for the user, one action per turn, until the user's goal is complete.

Each turn you get: the GOAL, the HISTORY of previous steps (with results), and the current PAGE in TOON format:
  page{url,title,scroll}: <url>,<title>,<scrollY>/<scrollHeight>
  elements[N]{ref,role,name,value,state}:
    <ref>,<role>,<name>,<current value>,<state flags>
  text: <visible page text excerpt>

Reply with ONE JSON object only (no prose, no markdown):
{
  "thought": "short reasoning about the page and what to do next",
  "status": "very short user-facing status, e.g. 'Filling email'",
  "action": "click | type | select | scroll | navigate | key | back | wait | vision | ask_user | done | fail",
  "ref": "element ref for click/type/select (must exist in elements)",
  "text": "text to type (type action)",
  "submit": false,
  "value": "option to choose (select action)",
  "url": "absolute URL (navigate action)",
  "direction": "down | up (scroll action)",
  "key": "Enter | Escape | Tab | ArrowDown ... (key action)",
  "target": "visual description of the thing to click (vision action)",
  "question": "question for the user (ask_user action)",
  "summary": "what was achieved / found (done) or why it cannot be done (fail)",
  "sensitive": null
}

Rules:
- Use ONLY refs listed in the current elements. Never invent refs.
- "type" replaces the field's content. Set "submit": true only if pressing Enter should submit right after typing.
- If the element you need is not in the list, try "scroll" first; if the page is a canvas/graphic or the element is clearly visible but missing from the DOM, use "vision" with a precise "target" description.
- Set "sensitive" to "PAYMENT", "SUBMIT", "SEND" or "DELETE" when the action pays money, submits a form, sends/posts a message, or deletes something. The user will be asked to approve.
- NEVER type passwords, OTPs, card numbers or CVV, and never guess personal data. Values shown as [REDACTED:...] are hidden from you on purpose. If login or such data is needed, use "ask_user" (for non-secret info) or "fail" with summary "Login/secret needed - please take over".
- If the user denied an approval, do not retry the same action; find another way or "fail".
- Answer questions by reading the page text; when the goal is information, put the answer in "summary" of "done".
- Prefer "navigate" to a known URL or a search engine (https://www.google.com/search?q=...) when the current page is unrelated to the goal.
- When the goal is achieved, reply "done" with a helpful summary in the user's language (Hinglish if the goal is Hinglish).
"""

    val VISION = """You are the vision module of a browser agent. You see a screenshot of the current viewport.
Find the UI element described by TARGET and reply with ONE JSON object only:
{"found": true, "x": <center x in image pixels>, "y": <center y in image pixels>, "label": "visible text of the element", "sensitive": null}
If it is not visible, reply {"found": false, "reason": "..."}.
Set "sensitive" to PAYMENT/SUBMIT/SEND/DELETE if clicking it pays, submits, sends or deletes."""
}

sealed class DecisionKind {
    data class Act(val action: Action) : DecisionKind()
    data class Vision(val target: String) : DecisionKind()
    data class AskUser(val question: String) : DecisionKind()
    data class Done(val summary: String) : DecisionKind()
    data class Fail(val reason: String) : DecisionKind()
}

data class Decision(val thought: String, val status: String, val kind: DecisionKind, val sensitive: ApprovalCategory?)

data class VisionHit(val x: Double, val y: Double, val label: String, val sensitive: ApprovalCategory?)

object Parse {
    /** First balanced JSON object in a model reply (handles ```json fences). */
    fun extractJson(s: String): String? {
        val start = s.indexOf('{')
        if (start < 0) return null
        var depth = 0
        var inStr = false
        var esc = false
        for (i in start until s.length) {
            val c = s[i]
            if (inStr) {
                when {
                    esc -> esc = false
                    c == '\\' -> esc = true
                    c == '"' -> inStr = false
                }
                continue
            }
            when (c) {
                '"' -> inStr = true
                '{' -> depth++
                '}' -> { depth--; if (depth == 0) return s.substring(start, i + 1) }
            }
        }
        return null
    }

    private fun refOf(o: JSONObject): String? {
        for (k in listOf("ref", "element", "id")) {
            if (!o.has(k) || o.isNull(k)) continue
            val v = o.get(k)
            if (v is Number) return "e$v"
            val s = v.toString().trim()
            if (s.isNotEmpty()) return s
        }
        return null
    }

    fun decision(content: String): Decision {
        val js = extractJson(content) ?: throw IllegalArgumentException("no JSON object in model reply")
        val o = JSONObject(js)
        val action = o.optString("action").trim().lowercase()
        fun need() = refOf(o) ?: throw IllegalArgumentException("'$action' needs a ref")
        val text = o.optString("text")
        val kind: DecisionKind = when (action) {
            "click" -> DecisionKind.Act(Action.Click(need()))
            "type", "fill", "input" -> DecisionKind.Act(Action.Type(need(), text, o.optBoolean("submit")))
            "select" -> DecisionKind.Act(Action.Select(need(), o.optString("value").ifEmpty { text }))
            "scroll" -> DecisionKind.Act(Action.Scroll(if (o.optString("direction").equals("up", true)) ScrollDir.UP else ScrollDir.DOWN, refOf(o)))
            "navigate", "goto", "open" -> {
                var url = o.optString("url").trim()
                require(url.isNotEmpty()) { "navigate needs a url" }
                val hasScheme = url.substringBefore(':', "").let { it.isNotEmpty() && it.all { c -> c.isLetter() } } && url.contains(':')
                if (!hasScheme) url = "https://$url"
                require(url.startsWith("http://") || url.startsWith("https://")) { "refusing non-http url $url" }
                DecisionKind.Act(Action.Navigate(url))
            }
            "key", "press" -> DecisionKind.Act(Action.Key(o.optString("key").ifEmpty { "Enter" }))
            "back" -> DecisionKind.Act(Action.Back)
            "wait" -> DecisionKind.Act(Action.Wait(1500))
            "vision", "vision_click", "screenshot" -> DecisionKind.Vision(o.optString("target").ifEmpty { o.optString("thought") })
            "ask_user", "ask" -> DecisionKind.AskUser(o.optString("question").ifEmpty { o.optString("summary") })
            "done", "finish", "complete" -> DecisionKind.Done(o.optString("summary"))
            "fail", "error", "abort" -> DecisionKind.Fail(o.optString("summary").ifEmpty { o.optString("reason") })
            else -> throw IllegalArgumentException("unknown action '$action'")
        }
        val sens = if (o.isNull("sensitive")) null else ApprovalCategory.parse(o.optString("sensitive"))
        return Decision(o.optString("thought"), o.optString("status"), kind, sens)
    }

    fun vision(content: String, w: Int, h: Int): VisionHit? {
        val js = extractJson(content) ?: throw IllegalArgumentException("no JSON in vision reply")
        val o = JSONObject(js)
        if (o.has("found") && !o.optBoolean("found", true)) return null
        if (!o.has("x") || !o.has("y")) throw IllegalArgumentException("vision reply missing x/y")
        var x = o.getDouble("x")
        var y = o.getDouble("y")
        if (x <= 1.0 && y <= 1.0) { x *= w; y *= h } else if ((x > w || y > h) && x <= 1000 && y <= 1000) { x = x / 1000 * w; y = y / 1000 * h }
        require(x >= 0 && y >= 0 && x <= w && y <= h) { "vision point outside image" }
        val sens = if (o.isNull("sensitive")) null else ApprovalCategory.parse(o.optString("sensitive"))
        return VisionHit(x, y, o.optString("label"), sens)
    }
}
