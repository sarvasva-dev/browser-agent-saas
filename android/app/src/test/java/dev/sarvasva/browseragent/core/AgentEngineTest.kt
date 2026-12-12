package dev.sarvasva.browseragent.core

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

// Same spec cases as backend/crates/agent-core/tests/agent_loop.rs, for the
// on-device Kotlin engine.

class ScriptLlm(vararg replies: String) : LlmClient {
    val queue = ArrayDeque(replies.toList())
    val seen = mutableListOf<Pair<Tier, String>>()
    override suspend fun complete(tier: Tier, messages: List<ChatMessage>, jsonMode: Boolean, maxTokens: Int?): LlmResponse {
        seen += tier to messages.last().content.toString()
        val c = queue.removeFirstOrNull() ?: """{"action":"fail","summary":"script ended"}"""
        return LlmResponse(c, "script", "m", "script#1", 100, 1)
    }
}

class MemLedger : Ledger {
    val steps = mutableListOf<StepRecord>()
    val grants = mutableListOf<Grant>()
    var final: SessionStatus? = null
    override fun appendStep(sessionId: String, rec: StepRecord) { steps += rec }
    override fun saveScreenshot(sessionId: String, seq: Int, shot: Screenshot) = "shot-$seq.jpg"
    override fun updateSession(sessionId: String, status: SessionStatus, stepsUsed: Int, tokensUsed: Int, summary: String?, host: String?) { final = status }
    override fun saveGrant(g: Grant) { grants += g }
}

class FakeDriver(var snap: DomSnapshot) : Driver {
    val acted = mutableListOf<Action>()
    val approvals = ArrayDeque<ApprovalDecision>()
    var asked = 0
    val failRefs = mutableSetOf<String>()
    val answers = ArrayDeque<String>()
    override suspend fun observeDom() = snap.copy(elements = snap.elements.map { it.copy() })
    override suspend fun observeVision() = Screenshot("aGVsbG8=", "image/png", 1600, 1200, 2.0)
    override suspend fun act(stepId: String, seq: Int, action: Action, description: String): StepResult {
        acted += action
        return StepResult(action.targetRef?.let { it !in failRefs } ?: true)
    }
    override suspend fun requestApproval(req: ApprovalRequest): ApprovalDecision { asked++; return approvals.removeFirstOrNull() ?: throw TakeoverException() }
    override suspend fun askUser(question: String) = answers.removeFirstOrNull() ?: throw StoppedException()
    override fun status(status: SessionStatus, message: String, step: Int, maxSteps: Int) {}
    override fun log(seq: Int, text: String, state: String) {}
}

fun formPage(): DomSnapshot {
    fun el(r: String, role: String, name: String, t: String? = null, v: String? = null) =
        DomElement(r, role, name, if (role == "button") "button" else "input", t, v)
    return DomSnapshot(
        url = "http://localhost/demo/form", title = "Demo",
        elements = listOf(
            el("e1", "textbox", "Full name"), el("e2", "textbox", "Email", "email"),
            el("e3", "textbox", "Password", "password", "hunter2"), el("e4", "button", "Register", "submit"),
        ),
    )
}

class AgentEngineTest {
    private fun run(llm: ScriptLlm, d: FakeDriver, l: MemLedger, cfg: AgentConfig = AgentConfig(), ocr: LocalOcr? = null) =
        runBlocking { AgentEngine(cfg, llm, 2500, ocr, l).run("s1", "Register me", Grants(emptyList()), d) }

    @Test fun formFillWithApprovalAndRedaction() {
        val llm = ScriptLlm(
            """{"action":"type","ref":"e1","text":"Sarvasva"}""",
            """{"action":"click","ref":"e4","sensitive":"SUBMIT"}""",
            """{"action":"done","summary":"Registered"}""",
        )
        val d = FakeDriver(formPage()).apply { approvals += ApprovalDecision.ONCE }
        val l = MemLedger()
        val out = run(llm, d, l)
        assertEquals(SessionStatus.DONE, out.status)
        assertEquals("Registered", out.summary)
        assertEquals(1, d.asked)
        assertEquals("ONCE", l.steps[1].approval)
        llm.seen.forEach { (_, p) -> assertFalse("password leaked", p.contains("hunter2")); assertTrue(p.contains("[REDACTED:password]")) }
    }

    @Test fun denyDoesNotAct() {
        val llm = ScriptLlm("""{"action":"click","ref":"e4"}""", """{"action":"fail","summary":"no"}""")
        val d = FakeDriver(formPage()).apply { approvals += ApprovalDecision.DENY }
        val out = run(llm, d, MemLedger())
        assertEquals(SessionStatus.FAILED, out.status)
        assertTrue(d.acted.isEmpty())
        assertTrue(llm.seen[1].second.contains("DENIED by user"))
    }

    @Test fun holdThenTakeover() {
        val d = FakeDriver(formPage())
        val out = run(ScriptLlm("""{"action":"click","ref":"e4"}"""), d, MemLedger())
        assertEquals(SessionStatus.TAKEN_OVER, out.status)
        assertTrue(d.acted.isEmpty())
    }

    @Test fun maxStepsAndLoopGuard() {
        val replies = (0 until 10).map { """{"action":"scroll","direction":"${if (it % 2 == 0) "down" else "up"}"}""" }.toTypedArray()
        val out = run(ScriptLlm(*replies), FakeDriver(formPage()), MemLedger(), AgentConfig(maxSteps = 4))
        assertEquals(SessionStatus.FAILED, out.status)
        assertEquals(4, out.stepsUsed)
        val d = FakeDriver(formPage())
        val out2 = run(ScriptLlm(*Array(3) { """{"action":"click","ref":"e1"}""" }), d, MemLedger())
        assertEquals(SessionStatus.TAKEN_OVER, out2.status)
        assertEquals(2, d.acted.size)
    }

    @Test fun blockedDomainNeverReachesLlm() {
        val llm = ScriptLlm()
        val out = run(llm, FakeDriver(formPage().copy(url = "https://retail.onlinesbi.sbi/x")), MemLedger())
        assertEquals(SessionStatus.TAKEN_OVER, out.status)
        assertTrue(llm.seen.isEmpty())
    }

    @Test fun visionC1LocalOcrScaledByDpr() {
        val ocr = object : LocalOcr { override suspend fun ocr(shot: Screenshot) = listOf(WordBox("Play", 200.0, 100.0, 300.0, 140.0, 0.9)) }
        val llm = ScriptLlm("""{"action":"vision","target":"the \"Play\" button"}""", """{"action":"done","summary":"ok"}""")
        val d = FakeDriver(formPage())
        val l = MemLedger()
        assertEquals(SessionStatus.DONE, run(llm, d, l, ocr = ocr).status)
        assertEquals(listOf<Action>(Action.VisionClick(125.0, 60.0)), d.acted)
        assertEquals(2, llm.seen.size)
        assertEquals("shot-1.jpg", l.steps[0].screenshot)
    }

    @Test fun visionC2AndSensitivePagePrivacy() {
        val llm = ScriptLlm("""{"action":"vision","target":"heart"}""", """{"found":true,"x":800,"y":600}""", """{"action":"done","summary":"ok"}""")
        val d = FakeDriver(formPage())
        assertEquals(SessionStatus.DONE, run(llm, d, MemLedger()).status)
        assertEquals(listOf<Action>(Action.VisionClick(400.0, 300.0)), d.acted)
        assertEquals(Tier.VISION, llm.seen[1].first)

        val llm2 = ScriptLlm("""{"action":"vision","target":"x"}""", """{"action":"vision","target":"x"}""")
        val out = run(llm2, FakeDriver(formPage().copy(sensitivePage = true)), MemLedger())
        assertEquals(SessionStatus.TAKEN_OVER, out.status)
        assertTrue(llm2.seen.none { it.first == Tier.VISION })
    }

    @Test fun inventedRefEscalatesToDeep() {
        val llm = ScriptLlm("""{"action":"click","ref":"e99"}""", """{"action":"done","summary":"ok"}""")
        run(llm, FakeDriver(formPage()), MemLedger())
        assertEquals(Tier.FAST, llm.seen[0].first)
        assertEquals(Tier.DEEP, llm.seen[1].first)
        assertTrue(llm.seen[1].second.contains("e99 does not exist"))
    }

    @Test fun askUserAndInvalidJson() {
        val llm = ScriptLlm("garbage", """{"action":"ask_user","question":"Email?"}""", """{"action":"done","summary":"ok"}""")
        val d = FakeDriver(formPage()).apply { answers += "a@b.c" }
        val l = MemLedger()
        assertEquals(SessionStatus.DONE, run(llm, d, l).status)
        assertTrue(llm.seen[2].second.contains("user answered"))
        assertEquals(SessionStatus.DONE, l.final)
    }
}

class SafetyTest {
    @Test fun toonAndRedact() {
        val s = formPage()
        Redact.snapshot(s)
        assertEquals("[REDACTED:password]", s.find("e3")!!.value)
        val t = Toon.encode(s, 100, 100)
        assertTrue(t.contains("elements[4]{ref,role,name,value,state}:"))
        assertTrue(t.contains("  e1,textbox,Full name,,\n"))
        assertTrue(Redact.luhn("4111 1111 1111 1111"))
        assertEquals("x [REDACTED:card] y", Redact.scrubText("x 4111111111111111 y"))
    }

    @Test fun policy() {
        fun c(n: String) = Policy.classify(Action.Click("e1"), DomSnapshot("u", elements = listOf(DomElement("e1", "button", n, "button"))), null)
        assertEquals(ApprovalCategory.PAYMENT, c("Place your order"))
        assertEquals(ApprovalCategory.DELETE, c("Delete repository"))
        assertEquals(ApprovalCategory.SEND, c("Send"))
        assertEquals(ApprovalCategory.SUBMIT, c("Register"))
        assertNull(c("Next page"))
        assertTrue(Policy.hostBlocked("foo.bank", Policy.DEFAULT_BLOCKLIST) != null)
        assertNull(Policy.hostBlocked("notaxisbank.com", Policy.DEFAULT_BLOCKLIST))
        val g = Grants(emptyList())
        assertNull(g.record(ApprovalDecision.ALWAYS, ApprovalCategory.PAYMENT, "a.com"))
        assertFalse(Grants(listOf(Grant(ApprovalCategory.PAYMENT, null))).allows(ApprovalCategory.PAYMENT, "a.com"))
    }

    @Test fun parsing() {
        assertEquals(DecisionKind.Act(Action.Click("e7")), Parse.decision("""{"action":"click","ref":7}""").kind)
        assertEquals(DecisionKind.Act(Action.Navigate("https://example.com")), Parse.decision("""{"action":"navigate","url":"example.com"}""").kind)
        assertTrue(runCatching { Parse.decision("""{"action":"navigate","url":"javascript:alert(1)"}""") }.isFailure)
        assertEquals(DecisionKind.Done("ok {x}"), Parse.decision("""```json
{"thought":"a } b","action":"done","summary":"ok {x}"}
```""").kind)
        assertEquals(720.0, Parse.vision("""{"found":true,"x":900,"y":500}""", 800, 600)!!.x, 0.01)
        assertEquals("example.com", hostOf("https://User@Example.com:8080/a"))
    }
}
