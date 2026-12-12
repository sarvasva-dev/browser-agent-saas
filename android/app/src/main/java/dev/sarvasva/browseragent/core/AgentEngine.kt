package dev.sarvasva.browseragent.core

import kotlinx.coroutines.delay
import java.util.UUID

// On-device agent loop (Part 3 §2, §12) — Kotlin mirror of agent-core agent.rs.
// observe -> plan -> approval gate -> act -> verify, DOM first, vision fallback
// (C1 on-device OCR, then C2 cloud VLM).

class TakeoverException : Exception("user took over")
class StoppedException : Exception("stopped by user")

interface Driver {
    suspend fun observeDom(): DomSnapshot
    suspend fun observeVision(): Screenshot
    suspend fun act(stepId: String, seq: Int, action: Action, description: String): StepResult
    /** Must HOLD until the user answers — no auto-approve. */
    suspend fun requestApproval(req: ApprovalRequest): ApprovalDecision
    suspend fun askUser(question: String): String
    fun status(status: SessionStatus, message: String, step: Int, maxSteps: Int)
    fun log(seq: Int, text: String, state: String)
}

data class StepRecord(
    val stepId: String,
    val seq: Int,
    val action: String,
    val targetRef: String?,
    val description: String,
    val thought: String,
    val provider: String?,
    val model: String?,
    val keyLabel: String?,
    val tokens: Int,
    var approval: String = "NOT_REQUIRED",
    var ok: Boolean = false,
    var result: String = "",
    val screenshot: String? = null,
    val url: String = "",
)

interface Ledger {
    fun appendStep(sessionId: String, rec: StepRecord)
    fun saveScreenshot(sessionId: String, seq: Int, shot: Screenshot): String?
    fun updateSession(sessionId: String, status: SessionStatus, stepsUsed: Int, tokensUsed: Int, summary: String?, host: String?)
    fun saveGrant(g: Grant)
}

data class WordBox(val text: String, val x0: Double, val y0: Double, val x1: Double, val y1: Double, val confidence: Double = 1.0)

interface LocalOcr {
    suspend fun ocr(shot: Screenshot): List<WordBox>
}

data class AgentConfig(
    val maxSteps: Int = 30,
    val tokenBudget: Int = 200_000,
    val maxElements: Int = 150,
    val maxText: Int = 2500,
    val blocklist: List<String> = Policy.DEFAULT_BLOCKLIST,
    val visionMinConf: Double = 0.5,
    val cloudVisionOnSensitive: Boolean = false,
    val historyWindow: Int = 15,
)

data class Outcome(val status: SessionStatus, val summary: String, val stepsUsed: Int, val tokensUsed: Int, val durationMs: Long)

object Vision {
    private fun norm(s: String) = s.filter { it.isLetterOrDigit() || it.isWhitespace() }.lowercase().split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ")

    sealed class Match { data class Hit(val x: Double, val y: Double, val text: String) : Match(); data class Ambiguous(val n: Int) : Match(); object None : Match() }

    fun matchLabel(boxes: List<WordBox>, label: String, minConf: Double): Match {
        val want = norm(label)
        if (want.isEmpty()) return Match.None
        val good = boxes.filter { it.confidence >= minConf }
        val exact = good.filter { norm(it.text) == want }
        val pool = exact.ifEmpty {
            good.filter { b -> val t = norm(b.text); t.isNotEmpty() && (t.contains(want) || (want.contains(t) && t.length >= 3)) }
        }
        return when (pool.size) {
            0 -> Match.None
            1 -> pool[0].let { Match.Hit((it.x0 + it.x1) / 2, (it.y0 + it.y1) / 2, it.text) }
            else -> Match.Ambiguous(pool.size)
        }
    }

    fun labelFromTarget(target: String): String {
        Regex("[\"'“]([^\"'”]+)[\"'”]").find(target)?.let { return it.groupValues[1].trim() }
        return target.trim()
    }
}

class AgentEngine(
    private val cfg: AgentConfig,
    private val llm: LlmClient,
    private val fastTokenLimit: Int,
    private val ocr: LocalOcr?,
    private val ledger: Ledger,
) {
    private var seq = 0
    private var tokens = 0
    private val history = mutableListOf<String>()
    private var domFailures = 0
    private var visionFailures = 0
    private var parseFailures = 0
    private var llmCalls = 0
    private var host = ""
    private val guard = LoopGuard()

    private class Finish(val status: SessionStatus, val summary: String) : Exception(summary)

    suspend fun run(sessionId: String, goal: String, grants: Grants, d: Driver): Outcome {
        val t0 = System.currentTimeMillis()
        val (status, summary) = try {
            loop(sessionId, goal, grants, d)
            SessionStatus.FAILED to "Unexpected end"
        } catch (f: Finish) {
            f.status to f.summary
        } catch (_: TakeoverException) {
            SessionStatus.TAKEN_OVER to "Aapne control le liya (takeover)."
        } catch (_: StoppedException) {
            SessionStatus.STOPPED to "Task aapne rok diya."
        } catch (e: kotlinx.coroutines.CancellationException) {
            SessionStatus.STOPPED to "Task rok diya gaya."
        } catch (e: Exception) {
            SessionStatus.FAILED to (e.message ?: e.toString())
        }
        val out = Outcome(status, summary, seq, tokens, System.currentTimeMillis() - t0)
        ledger.updateSession(sessionId, status, seq, tokens, summary, host.ifEmpty { null })
        d.status(status, summary, seq, cfg.maxSteps)
        return out
    }

    private suspend fun complete(d: Driver, tier0: Tier, msgs: List<ChatMessage>, json: Boolean, maxTok: Int? = null): LlmResponse {
        var tier = tier0
        var waits = 0
        var escalated = false
        while (true) {
            llmCalls++
            try {
                val r = llm.complete(tier, msgs, json, maxTok)
                tokens += if (r.tokens > 0) r.tokens else msgs.sumOf { Toon.estimateTokens(it.content.toString()) } + Toon.estimateTokens(r.content)
                return r
            } catch (e: LlmException) {
                when {
                    e.coolingDownSec != null && waits < 3 -> {
                        waits++
                        val s = e.coolingDownSec.coerceIn(2, 60)
                        d.status(SessionStatus.RUNNING, "Saari API keys rate-limited — ${s}s ruk raha hai…", seq, cfg.maxSteps)
                        delay(s * 1000)
                    }
                    !e.notConfigured && !escalated && tier == Tier.FAST -> { escalated = true; tier = Tier.DEEP }
                    else -> throw e
                }
            }
        }
    }

    private suspend fun loop(sessionId: String, goal: String, grants: Grants, d: Driver) {
        val max = cfg.maxSteps
        while (true) {
            if (seq >= max) throw Finish(SessionStatus.FAILED, "Max steps ($max) poore ho gaye — task adhoora reh gaya.")
            if (tokens >= cfg.tokenBudget) throw Finish(SessionStatus.FAILED, "Token budget khatam ho gaya.")
            if (llmCalls > max * 2 + 5) throw Finish(SessionStatus.FAILED, "Model se sahi jawab nahi mil raha.")
            d.status(SessionStatus.RUNNING, "Page dekh raha hai…", seq, max)
            val snap = d.observeDom()
            Redact.snapshot(snap)
            host = snap.host
            Policy.hostBlocked(host, cfg.blocklist)?.let {
                throw Finish(SessionStatus.TAKEN_OVER, "$host sensitive list mein hai ($it) — agent yahan kaam nahi karega, khud karo.")
            }
            val toon = Toon.encode(snap, cfg.maxElements, cfg.maxText)
            val hist = if (history.isEmpty()) "(none yet)" else history.takeLast(cfg.historyWindow).joinToString("\n")
            val hint = if (domFailures >= 2) "NOTE: element actions failed repeatedly; consider the 'vision' action with a precise target.\n" else ""
            val user = "GOAL: $goal\n\nHISTORY:\n$hist\n\n${hint}PAGE:\n$toon"
            val est = Toon.estimateTokens(user) + Toon.estimateTokens(Prompts.SYSTEM)
            val tier = if (domFailures > 0 || parseFailures > 0 || est > fastTokenLimit) Tier.DEEP else Tier.FAST
            d.status(SessionStatus.RUNNING, "Soch raha hai…", seq, max)
            val resp = try {
                complete(d, tier, listOf(ChatMessage.system(Prompts.SYSTEM), ChatMessage.user(user)), true)
            } catch (e: LlmException) {
                throw Finish(SessionStatus.FAILED, e.message ?: "LLM error")
            }
            val decision = try {
                Parse.decision(resp.content).also { parseFailures = 0 }
            } catch (e: Exception) {
                parseFailures++
                if (parseFailures >= 3) throw Finish(SessionStatus.FAILED, "Model ka jawab samajh nahi aaya: ${e.message}")
                history += "(your previous reply was invalid: ${e.message}; reply with valid JSON)"
                continue
            }
            d.status(SessionStatus.RUNNING, decision.status.ifEmpty { "Kaam kar raha hai…" }, seq, max)

            when (val k = decision.kind) {
                is DecisionKind.Done -> throw Finish(SessionStatus.DONE, k.summary.ifBlank { "Task complete." })
                is DecisionKind.Fail -> throw Finish(SessionStatus.FAILED, k.reason.ifBlank { "Agent aage nahi badh paya." })
                is DecisionKind.AskUser -> {
                    seq++
                    d.status(SessionStatus.WAITING_USER, k.question, seq, max)
                    d.log(seq, "Sawal: ${k.question}", "waiting")
                    val ans = d.askUser(k.question)
                    d.log(seq, "Sawal: ${k.question}", "done")
                    history += "$seq. ASK_USER \"${k.question}\" -> user answered: \"$ans\""
                    ledger.appendStep(sessionId, StepRecord(UUID.randomUUID().toString(), seq, "ASK_USER", null, k.question, decision.thought,
                        resp.provider, resp.model, resp.keyLabel, resp.tokens, ok = true, result = "answered", url = snap.url))
                }
                is DecisionKind.Vision -> {
                    val hit = vision(sessionId, goal, d, snap, k.target)
                    if (hit != null) {
                        visionFailures = 0
                        execute(sessionId, d, snap, hit.first, hit.second ?: decision.sensitive, decision.thought, resp, hit.third, grants)
                    } else {
                        visionFailures++
                        history += "(vision could not locate \"${k.target}\" on screen)"
                        if (visionFailures >= 2) throw Finish(SessionStatus.TAKEN_OVER, "Screen par \"${k.target.trunc(60)}\" nahi mila — khud karo (takeover).")
                    }
                }
                is DecisionKind.Act -> {
                    val r = k.action.targetRef
                    if (r != null && snap.find(r) == null) {
                        domFailures++
                        history += "(ref $r does not exist on the current page)"
                        continue
                    }
                    execute(sessionId, d, snap, k.action, decision.sensitive, decision.thought, resp, null, grants)
                }
            }
        }
    }

    private suspend fun vision(sessionId: String, goal: String, d: Driver, snap: DomSnapshot, target: String): Triple<Action, ApprovalCategory?, String?>? {
        d.status(SessionStatus.RUNNING, "Screen dekh raha hai (vision)…", seq, cfg.maxSteps)
        val shot = d.observeVision()
        val path = ledger.saveScreenshot(sessionId, seq + 1, shot)
        val dpr = if (shot.dpr > 0) shot.dpr else 1.0
        ocr?.let { engine ->
            try {
                when (val m = Vision.matchLabel(engine.ocr(shot), Vision.labelFromTarget(target), cfg.visionMinConf)) {
                    is Vision.Match.Hit -> return Triple(Action.VisionClick(m.x / dpr, m.y / dpr), null, path)
                    else -> Unit
                }
            } catch (_: Exception) { /* C1 unavailable -> C2 */ }
        }
        if (snap.sensitivePage && !cfg.cloudVisionOnSensitive) {
            history += "(cloud vision skipped: login/payment page screenshots never leave the device)"
            return null
        }
        val resp = try {
            complete(d, Tier.VISION, listOf(
                ChatMessage.system(Prompts.VISION),
                ChatMessage.userWithImage("GOAL: $goal\nTARGET: $target\nImage size: ${shot.width}x${shot.height} pixels.", shot.mime, shot.base64),
            ), true, 300)
        } catch (e: LlmException) {
            history += "(cloud vision unavailable: ${e.message})"
            return null
        }
        val hit = try { Parse.vision(resp.content, shot.width, shot.height) } catch (_: Exception) { null } ?: return null
        return Triple(Action.VisionClick(hit.x / dpr, hit.y / dpr), hit.sensitive, path)
    }

    private suspend fun execute(
        sessionId: String, d: Driver, snap: DomSnapshot, action: Action, llmFlag: ApprovalCategory?,
        thought: String, resp: LlmResponse, screenshot: String?, grants: Grants,
    ) {
        val max = cfg.maxSteps
        if (action is Action.Navigate) {
            val h = hostOf(action.url)
            Policy.hostBlocked(h, cfg.blocklist)?.let { throw Finish(SessionStatus.TAKEN_OVER, "$h sensitive list mein hai ($it) — wahan khud jao.") }
        }
        if (guard.observe(snap.url, action) >= 3) {
            throw Finish(SessionStatus.TAKEN_OVER, "Agent ek hi action (${action.describe(snap)}) baar baar kar raha tha — khud dekho.")
        }
        seq++
        val stepId = UUID.randomUUID().toString()
        val desc = action.describe(snap)
        val rec = StepRecord(stepId, seq, action.kind, action.targetRef, desc, thought, resp.provider, resp.model, resp.keyLabel, resp.tokens,
            screenshot = screenshot, url = snap.url)
        Policy.classify(action, snap, llmFlag)?.let { cat ->
            if (grants.allows(cat, host)) {
                rec.approval = "AUTO_GRANTED"
            } else {
                d.status(SessionStatus.WAITING_APPROVAL, "Approval chahiye", seq, max)
                d.log(seq, desc, "approval")
                val preview = if (thought.isEmpty()) "$desc — $host" else "$desc — $host\n${thought.trunc(200)}"
                val dec = d.requestApproval(ApprovalRequest(stepId, cat, host, preview, action))
                grants.record(dec, cat, host)?.let { ledger.saveGrant(it) }
                rec.approval = dec.name
                if (dec == ApprovalDecision.DENY) {
                    rec.ok = false; rec.result = "denied by user"
                    d.log(seq, desc, "denied")
                    history += "$seq. $desc -> DENIED by user (do not retry this)"
                    ledger.appendStep(sessionId, rec)
                    return
                }
                d.status(SessionStatus.RUNNING, "Approved — kar raha hai…", seq, max)
            }
        }
        d.log(seq, desc, "running")
        val r = d.act(stepId, seq, action, desc)
        rec.ok = r.ok
        rec.result = r.detail ?: if (r.ok) "ok" else "failed"
        d.log(seq, desc, if (r.ok) "done" else "failed")
        history += "$seq. $desc -> ${if (r.ok) "ok" else "FAILED"}${r.detail?.let { " (${it.trunc(120)})" } ?: ""}"
        if (r.ok) domFailures = 0 else if (action.targetRef != null) domFailures++
        ledger.appendStep(sessionId, rec)
        ledger.updateSession(sessionId, SessionStatus.RUNNING, seq, tokens, null, host)
    }
}
