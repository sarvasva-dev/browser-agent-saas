package dev.sarvasva.browseragent

import android.Manifest
import android.annotation.SuppressLint
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.View
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import androidx.core.widget.doAfterTextChanged
import androidx.lifecycle.lifecycleScope
import com.google.android.material.bottomsheet.BottomSheetDialog
import dev.sarvasva.browseragent.browser.AgentUi
import dev.sarvasva.browseragent.browser.MlKitOcr
import dev.sarvasva.browseragent.browser.WebViewDriver
import dev.sarvasva.browseragent.core.AgentConfig
import dev.sarvasva.browseragent.core.AgentEngine
import dev.sarvasva.browseragent.core.ApprovalCategory
import dev.sarvasva.browseragent.core.ApprovalDecision
import dev.sarvasva.browseragent.core.ApprovalRequest
import dev.sarvasva.browseragent.core.Grants
import dev.sarvasva.browseragent.core.LlmRouter
import dev.sarvasva.browseragent.core.SessionStatus
import dev.sarvasva.browseragent.databinding.ActivityMainBinding
import dev.sarvasva.browseragent.databinding.SheetApprovalBinding
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import java.util.UUID

class MainActivity : AppCompatActivity(), AgentUi {
    private lateinit var b: ActivityMainBinding
    private val app get() = application as App
    private val injectedJs by lazy { assets.open("injected.js").bufferedReader().use { it.readText() } }

    private var job: Job? = null
    private var endReason: String? = null
    private var pendingApproval: Pair<ApprovalRequest, CompletableDeferred<ApprovalDecision>>? = null
    private var pendingAsk: CompletableDeferred<String>? = null
    private var approvalSheet: BottomSheetDialog? = null
    private var lastGoal = ""
    private val logLines = linkedMapOf<String, String>()

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        b = ActivityMainBinding.inflate(layoutInflater)
        setContentView(b.root)

        WebView.setWebContentsDebuggingEnabled(BuildConfig.DEBUG)
        b.web.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            loadWithOverviewMode = true
            useWideViewPort = true
            builtInZoomControls = true
            displayZoomControls = false
            setSupportMultipleWindows(false)
        }
        b.web.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, req: WebResourceRequest): Boolean {
                val u = req.url
                if (u.scheme == "http" || u.scheme == "https") return false
                // intent://, tel:, mailto: … hand to the system only when the user (not the agent) is driving.
                if (job?.isActive != true) runCatching { startActivity(Intent(Intent.ACTION_VIEW, u)) }
                return true
            }
            override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) { b.url.setText(url) }
            override fun onPageFinished(view: WebView, url: String) { b.url.setText(url); updateNav() }
        }
        b.web.webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView, p: Int) {
                b.progress.visibility = if (p in 1..99) View.VISIBLE else View.GONE
                b.progress.progress = p
            }
        }

        b.url.setOnEditorActionListener { _, id, _ ->
            if (id == EditorInfo.IME_ACTION_GO || id == EditorInfo.IME_ACTION_DONE) { openTyped(b.url.text.toString()); true } else false
        }
        b.btnBack.setOnClickListener { if (b.web.canGoBack()) b.web.goBack() }
        b.btnForward.setOnClickListener { if (b.web.canGoForward()) b.web.goForward() }
        b.btnReload.setOnClickListener { b.web.reload() }
        b.goal.doAfterTextChanged { b.btnStart.isEnabled = !it.isNullOrBlank() && job?.isActive != true }
        b.btnStart.setOnClickListener { start(b.goal.text.toString().trim()) }
        b.btnStop.setOnClickListener { end("stop") }
        b.btnTakeover.setOnClickListener { end("takeover") }
        b.btnApprovalPending.setOnClickListener { pendingApproval?.let { showApprovalSheet(it.first) } }
        b.btnAsk.setOnClickListener { sendAnswer() }
        b.askInput.setOnEditorActionListener { _, _, _ -> sendAnswer(); true }
        b.btnNew.setOnClickListener { resetToIdle() }
        b.btnRetry.setOnClickListener { resetToIdle(); start(lastGoal) }
        b.stepsToggle.setOnClickListener {
            val show = b.stepsScroll.visibility != View.VISIBLE
            b.stepsScroll.visibility = if (show) View.VISIBLE else View.GONE
            b.stepsToggle.text = if (show) "≡ Steps chhupao" else "≡ Steps dikhao"
        }
        b.navHome.setOnClickListener { b.web.loadUrl(app.settings.homeUrl) }
        b.navHistory.setOnClickListener { startActivity(Intent(this, HistoryActivity::class.java)) }
        b.navSettings.setOnClickListener { startActivity(Intent(this, SettingsActivity::class.java)) }

        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (b.web.canGoBack() && job?.isActive != true) b.web.goBack() else { isEnabled = false; onBackPressedDispatcher.onBackPressed() }
            }
        })

        if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
        }
        app.store.failOrphans()
        val shared = intent?.getStringExtra(Intent.EXTRA_TEXT)
        when {
            intent?.data != null -> b.web.loadUrl(intent.data.toString())
            shared != null && shared.startsWith("http") -> b.web.loadUrl(shared)
            savedInstanceState != null -> b.web.restoreState(savedInstanceState)
            else -> b.web.loadUrl(app.settings.homeUrl)
        }
        if (!app.settings.routerConfig().providers.any()) {
            Toast.makeText(this, "Pehle Settings mein LLM API key daalo", Toast.LENGTH_LONG).show()
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        if (intent.getBooleanExtra(AgentService.EXTRA_STOP, false)) end("stop")
        intent.data?.let { if (job?.isActive != true) b.web.loadUrl(it.toString()) }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        b.web.saveState(outState)
    }

    private fun updateNav() {
        b.btnBack.alpha = if (b.web.canGoBack()) 1f else .4f
        b.btnForward.alpha = if (b.web.canGoForward()) 1f else .4f
    }

    private fun openTyped(text: String) {
        val t = text.trim()
        if (t.isEmpty()) return
        val url = when {
            t.startsWith("http://") || t.startsWith("https://") -> t
            t.contains('.') && !t.contains(' ') -> "https://$t"
            else -> "https://www.google.com/search?q=" + Uri.encode(t)
        }
        b.web.loadUrl(url)
        hideKeyboard()
        b.web.requestFocus()
    }

    private fun hideKeyboard() {
        (getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager).hideSoftInputFromWindow(b.root.windowToken, 0)
    }

    // ------------------------------------------------------------------
    // Session lifecycle
    // ------------------------------------------------------------------

    private fun start(goal: String) {
        if (goal.isBlank() || job?.isActive == true) return
        val router = LlmRouter(app.settings.routerConfig())
        if (!router.isConfigured) {
            Toast.makeText(this, "Settings mein kam se kam ek LLM API key daalo", Toast.LENGTH_LONG).show()
            startActivity(Intent(this, SettingsActivity::class.java))
            return
        }
        lastGoal = goal
        endReason = null
        logLines.clear()
        hideKeyboard()
        b.goal.setText("")
        b.goalBar.visibility = View.GONE
        b.runCard.visibility = View.VISIBLE
        b.runButtons.visibility = View.VISIBLE
        b.doneBox.visibility = View.GONE
        b.runGoal.text = goal
        b.steps.text = ""
        status(SessionStatus.RUNNING, "Shuru kar raha hai…", 0, app.settings.maxSteps)

        val s = app.settings
        val cfg = AgentConfig(maxSteps = s.maxSteps, blocklist = s.blocklist, cloudVisionOnSensitive = s.cloudVisionOnSensitive)
        val sessionId = UUID.randomUUID().toString()
        app.store.createSession(sessionId, goal, cfg.maxSteps)
        AgentService.start(this, goal)
        val engine = AgentEngine(cfg, router, router.fastTokenLimit, if (s.localOcr) MlKitOcr() else null, app.store)
        val driver = WebViewDriver(b.web, injectedJs, this)
        job = lifecycleScope.launch {
            val out = try {
                engine.run(sessionId, goal, Grants(app.store.grants()), driver)
            } finally {
                AgentService.stop(this@MainActivity)
            }
            val status = when (endReason) {
                "takeover" -> SessionStatus.TAKEN_OVER
                else -> out.status
            }
            if (status != out.status) app.store.updateSession(sessionId, status, out.stepsUsed, out.tokensUsed, "Aapne control le liya (takeover).", null)
            showDone(status, if (status == SessionStatus.TAKEN_OVER && endReason != null) "Aapne control le liya — page ab aapka hai." else out.summary, out.stepsUsed, out.durationMs)
            AgentService.notifyDone(this@MainActivity, status == SessionStatus.DONE, out.summary)
        }
    }

    private fun end(reason: String) {
        if (job?.isActive != true) return
        endReason = reason
        approvalSheet?.dismiss()
        pendingApproval?.second?.cancel()
        pendingAsk?.cancel()
        job?.cancel(CancellationException(reason))
    }

    private fun resetToIdle() {
        b.runCard.visibility = View.GONE
        b.goalBar.visibility = View.VISIBLE
        b.btnStart.isEnabled = !b.goal.text.isNullOrBlank()
    }

    private fun showDone(status: SessionStatus, summary: String, steps: Int, ms: Long) {
        pendingApproval = null
        pendingAsk = null
        b.btnApprovalPending.visibility = View.GONE
        b.askBox.visibility = View.GONE
        b.runButtons.visibility = View.GONE
        b.doneBox.visibility = View.VISIBLE
        val (title, color) = when (status) {
            SessionStatus.DONE -> "✓ Task complete" to R.color.ok
            SessionStatus.TAKEN_OVER -> "👁 Aapne control le liya" to R.color.warn
            SessionStatus.STOPPED -> "■ Task roka gaya" to R.color.warn
            else -> "✕ Task ruk gaya" to R.color.bad
        }
        b.runStatus.text = title
        b.runStatus.setTextColor(ContextCompat.getColor(this, color))
        b.doneSummary.text = summary
        b.doneStats.text = "$steps steps · ~${ms / 1000} sec"
        b.btnRetry.visibility = if (status == SessionStatus.DONE) View.GONE else View.VISIBLE
    }

    // ------------------------------------------------------------------
    // AgentUi
    // ------------------------------------------------------------------

    override fun status(status: SessionStatus, message: String, step: Int, maxSteps: Int) = runOnUiThread {
        if (status in setOf(SessionStatus.DONE, SessionStatus.FAILED, SessionStatus.STOPPED, SessionStatus.TAKEN_OVER)) return@runOnUiThread
        b.runStatus.setTextColor(ContextCompat.getColor(this, if (status == SessionStatus.WAITING_APPROVAL) R.color.warn else R.color.accent))
        b.runStatus.text = "●  $message"
        b.runStep.text = "Step $step/$maxSteps"
        b.runBar.progress = if (maxSteps > 0) step * 100 / maxSteps else 0
        AgentService.update(this, message, step, maxSteps)
    }

    override fun log(seq: Int, text: String, state: String) = runOnUiThread {
        val icon = when (state) { "done" -> "✓"; "failed" -> "✕"; "approval" -> "🔒"; "denied" -> "⛔"; "waiting" -> "?"; else -> "●" }
        logLines["$seq|$text"] = "$icon $seq. $text"
        b.steps.text = logLines.values.joinToString("\n")
        b.stepsScroll.post { b.stepsScroll.fullScroll(View.FOCUS_DOWN) }
    }

    override suspend fun approval(req: ApprovalRequest): ApprovalDecision {
        val d = CompletableDeferred<ApprovalDecision>()
        runOnUiThread {
            pendingApproval = req to d
            b.btnApprovalPending.visibility = View.VISIBLE
            showApprovalSheet(req)
            AgentService.notifyApproval(this, req.preview)
        }
        return try { d.await() } finally {
            runOnUiThread { pendingApproval = null; b.btnApprovalPending.visibility = View.GONE }
        }
    }

    private fun showApprovalSheet(req: ApprovalRequest) {
        approvalSheet?.dismiss()
        val sb = SheetApprovalBinding.inflate(layoutInflater)
        val dlg = BottomSheetDialog(this)
        dlg.setContentView(sb.root)
        sb.aCat.text = req.category.label
        sb.aHost.text = req.host
        sb.aPreview.text = req.preview
        sb.aSite.visibility = if (req.category == ApprovalCategory.PAYMENT) View.GONE else View.VISIBLE
        fun reply(d: ApprovalDecision) { pendingApproval?.second?.complete(d); dlg.dismiss() }
        sb.aOnce.setOnClickListener { reply(ApprovalDecision.ONCE) }
        sb.aTask.setOnClickListener { reply(ApprovalDecision.TASK) }
        sb.aSite.setOnClickListener { reply(ApprovalDecision.SITE) }
        sb.aDeny.setOnClickListener { reply(ApprovalDecision.DENY) }
        // Tapping outside = HOLD; the "Approval pending" button reopens it.
        dlg.show()
        approvalSheet = dlg
    }

    override suspend fun ask(question: String): String {
        val d = CompletableDeferred<String>()
        runOnUiThread {
            pendingAsk = d
            b.askBox.visibility = View.VISIBLE
            b.askText.text = "🤔 $question"
            b.askInput.requestFocus()
        }
        return try { d.await() } finally { runOnUiThread { pendingAsk = null; b.askBox.visibility = View.GONE } }
    }

    private fun sendAnswer() {
        val t = b.askInput.text.toString().trim()
        if (t.isEmpty()) return
        pendingAsk?.complete(t)
        b.askInput.setText("")
        hideKeyboard()
    }

    override fun onDestroy() {
        end("stop")
        b.web.destroy()
        super.onDestroy()
    }
}
