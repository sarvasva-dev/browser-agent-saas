package dev.sarvasva.browseragent.core

// TOON encoder, redaction and safety policy — Kotlin mirror of agent-core
// (toon.rs, redact.rs, policy.rs).

object Toon {
    fun cell(raw: String): String {
        val s = raw.replace('\n', ' ').replace('\r', ' ').replace('\t', ' ')
        val needs = s.contains(',') || s.contains('"') || s.contains(':') || s.startsWith(" ") || s.endsWith(" ")
        return if (needs) "\"" + s.replace("\"", "\\\"") + "\"" else s
    }

    private fun state(e: DomElement): String {
        val st = mutableListOf<String>()
        if (e.disabled) st += "disabled"
        if (e.checked) st += "checked"
        if (!e.inView) st += "offscreen"
        e.inputType?.let { if (it.isNotEmpty() && it != "text") st += "type=$it" }
        e.placeholder?.let { if (it.isNotEmpty() && e.name.isEmpty()) st += "ph=${it.trunc(40)}" }
        e.href?.let { if (it.isNotEmpty() && !it.startsWith("javascript:")) st += "href=${it.trunc(80)}" }
        e.options?.let { if (it.isNotEmpty()) st += "options=" + it.take(12).joinToString("|") { o -> o.trunc(30) } }
        return st.joinToString(" ")
    }

    fun encode(snap: DomSnapshot, maxElements: Int, maxText: Int): String {
        val sb = StringBuilder()
        sb.append("page{url,title,scroll}: ").append(cell(snap.url.trunc(200))).append(',')
            .append(cell(snap.title.trunc(120))).append(',')
            .append("${snap.viewport.scrollY.toInt()}/${snap.viewport.scrollHeight.toInt()}\n")
        val els = snap.elements.filter { it.inView } + snap.elements.filter { !it.inView }
        val shown = minOf(els.size, maxElements)
        sb.append("elements[$shown]{ref,role,name,value,state}:\n")
        for (e in els.take(maxElements)) {
            val name = e.name.ifEmpty { e.placeholder ?: "" }
            sb.append("  ").append(cell(e.ref)).append(',')
                .append(cell(e.role.ifEmpty { e.tag })).append(',')
                .append(cell(name.trunc(80))).append(',')
                .append(cell((e.value ?: "").trunc(60))).append(',')
                .append(cell(state(e))).append('\n')
        }
        if (snap.elements.size > shown) sb.append("  # ${snap.elements.size - shown} more elements omitted (scroll to see)\n")
        val t = snap.text.trim()
        if (t.isNotEmpty()) sb.append("text: ").append(t.replace('\n', ' ').trunc(maxText)).append('\n')
        return sb.toString()
    }

    fun estimateTokens(s: String) = (s.length + 3) / 4
}

object Redact {
    private val card = Regex("""\b\d(?:[ -]?\d){12,18}\b""")
    private val secretName = Regex("""(?i)pass(word|code)?|pin\b|otp|one[- ]?time|cvv|cvc|security code|card number|ssn|aadhaar|secret|api[ _-]?key|token""")
    private val otp = Regex("""^\s*\d{4,8}\s*$""")

    fun luhn(s: String): Boolean {
        val ds = s.filter { it.isDigit() }.map { it - '0' }
        if (ds.size < 13) return false
        var sum = 0
        ds.asReversed().forEachIndexed { i, d ->
            var v = d
            if (i % 2 == 1) { v *= 2; if (v > 9) v -= 9 }
            sum += v
        }
        return sum % 10 == 0
    }

    fun scrubText(s: String) = card.replace(s) { if (luhn(it.value)) "[REDACTED:card]" else it.value }

    fun snapshot(snap: DomSnapshot): Int {
        var n = 0
        for (e in snap.elements) {
            val v = e.value ?: continue
            if (v.isEmpty() || v.startsWith("[REDACTED")) continue
            val label = "${e.name} ${e.placeholder ?: ""}"
            val kind = when {
                e.inputType.equals("password", true) -> "password"
                secretName.containsMatchIn(label) -> if (otp.matches(v)) "otp" else "secret"
                luhn(v) && card.containsMatchIn(v) -> "card"
                else -> null
            }
            if (kind != null) { e.value = "[REDACTED:$kind]"; n++ } else {
                val s = scrubText(v)
                if (s != v) { e.value = s; n++ }
            }
        }
        snap.text = scrubText(snap.text)
        return n
    }
}

object Policy {
    private val payment = Regex("""(?i)\b(pay|payment|buy|purchase|checkout|check out|place (your )?order|order now|confirm (and )?pay|subscribe|upgrade|donate|add money|transfer|book now)\b|₹|\$\s?\d""")
    private val delete = Regex("""(?i)\b(delete|remove|erase|discard|deactivate|close account|cancel (my )?(order|subscription|account|booking)|unsubscribe|empty trash)\b""")
    private val send = Regex("""(?i)\b(send|post|publish|tweet|reply|share|comment|message|invite|email)\b""")
    private val submit = Regex("""(?i)\b(submit|register|sign ?up|create account|apply|confirm|finish|complete|save changes|update profile|book|reserve|accept|agree)\b""")

    val DEFAULT_BLOCKLIST = listOf(
        "onlinesbi.sbi", "netbanking.hdfcbank.com", "infinity.icicibank.com", "axisbank.com",
        "kotak.com", "uidai.gov.in", "incometax.gov.in", "*.bank", "*netbanking*",
    )

    private fun fromText(t: String, isSubmit: Boolean): ApprovalCategory? = when {
        payment.containsMatchIn(t) -> ApprovalCategory.PAYMENT
        delete.containsMatchIn(t) -> ApprovalCategory.DELETE
        send.containsMatchIn(t) -> ApprovalCategory.SEND
        submit.containsMatchIn(t) || isSubmit -> ApprovalCategory.SUBMIT
        else -> null
    }

    fun classify(action: Action, snap: DomSnapshot?, llmFlag: ApprovalCategory?): ApprovalCategory? {
        val heuristic = when (action) {
            is Action.Click -> snap?.find(action.ref)?.let { e ->
                val isSubmit = e.inputType == "submit"
                val clickable = e.role in setOf("button", "link", "menuitem", "") || e.tag == "button" || isSubmit
                if (clickable) {
                    val label = if (e.tag == "input" && e.value != null) "${e.name} ${e.value}" else e.name
                    fromText(label, isSubmit)
                } else null
            }
            is Action.Type -> if (action.submit) ApprovalCategory.SUBMIT else null
            is Action.Key -> if (action.key.equals("enter", true)) (llmFlag ?: ApprovalCategory.SUBMIT) else null
            else -> null
        }
        return when {
            heuristic != null && llmFlag != null -> if (heuristic.rank >= llmFlag.rank) heuristic else llmFlag
            else -> heuristic ?: llmFlag
        }
    }

    fun hostBlocked(host: String, patterns: List<String>): String? {
        val h = host.lowercase()
        for (raw in patterns) {
            val p = raw.trim().lowercase()
            if (p.isEmpty()) continue
            val hit = when {
                p.length > 2 && p.startsWith("*") && p.endsWith("*") -> h.contains(p.substring(1, p.length - 1))
                p.startsWith("*.") -> { val s = p.substring(2); h == s || h.endsWith(".$s") }
                else -> h == p || h.endsWith(".$p")
            }
            if (hit) return p
        }
        return null
    }
}

data class Grant(val category: ApprovalCategory, val host: String?)

class Grants(persisted: Collection<Grant>) {
    private val task = mutableSetOf<ApprovalCategory>()
    private val saved = persisted.toMutableSet()

    fun allows(c: ApprovalCategory, host: String): Boolean {
        if (c in task) return true
        if (c == ApprovalCategory.PAYMENT) return false
        return Grant(c, null) in saved || Grant(c, host) in saved
    }

    /** Returns a grant to persist, if any. PAYMENT never persists beyond the task. */
    fun record(d: ApprovalDecision, c: ApprovalCategory, host: String): Grant? = when (d) {
        ApprovalDecision.ONCE, ApprovalDecision.DENY -> null
        ApprovalDecision.TASK -> { task += c; null }
        ApprovalDecision.SITE, ApprovalDecision.ALWAYS -> {
            task += c
            if (c == ApprovalCategory.PAYMENT) null
            else Grant(c, if (d == ApprovalDecision.SITE) host else null).also { saved += it }
        }
    }
}

class LoopGuard {
    private var last: String? = null
    private var count = 0
    fun observe(url: String, a: Action): Int {
        val sig = "$url|${a.signature()}"
        if (sig == last) count++ else { last = sig; count = 1 }
        return count
    }
}
