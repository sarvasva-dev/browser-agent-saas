package dev.sarvasva.browseragent

import android.os.Bundle
import android.text.InputType
import android.view.View
import android.widget.CheckBox
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import androidx.lifecycle.lifecycleScope
import com.google.android.material.button.MaterialButton
import dev.sarvasva.browseragent.core.ChatMessage
import dev.sarvasva.browseragent.core.LlmRouter
import dev.sarvasva.browseragent.core.Tier
import kotlinx.coroutines.launch

/**
 * S13-style settings: LLM providers (Continue-style: base URL + key pool +
 * models per tier), budgets, blocklist, privacy toggles. Keys are stored in
 * Keystore-backed encrypted prefs and are never shown again in full.
 */
class SettingsActivity : AppCompatActivity() {
    private val app get() = application as App
    private val fields = linkedMapOf<String, EditText>()
    private lateinit var col: LinearLayout

    private fun dp(v: Int) = (v * resources.displayMetrics.density).toInt()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        title = "Settings"
        val scroll = ScrollView(this).apply { fitsSystemWindows = true; setBackgroundColor(ContextCompat.getColor(context, R.color.bg)) }
        col = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(dp(16), dp(16), dp(16), dp(32)) }
        scroll.addView(col)
        setContentView(scroll)
        val s = app.settings

        header("⚙ Settings")
        note("Phone standalone hai: agent, history aur screenshots sab isi phone par. Internet sirf LLM API ke liye. Keys Android Keystore se encrypted save hoti hain.")

        section("Inferway (fast tier, free quota)")
        field("inferway_key", "API key(s) — comma se multiple", secret = true)
        field("inferway_base", "Base URL")
        field("inferway_fast", "Fast model")
        field("inferway_vision", "Vision model (optional)")

        section("NVIDIA NIM (deep tier + vision)")
        field("nvidia_key", "API key(s) nvapi-… — comma se multiple", secret = true)
        field("nvidia_base", "Base URL")
        field("nvidia_deep", "Deep model")
        field("nvidia_vision", "Vision model")

        section("Custom OpenAI-compatible (OpenRouter / Groq / apna server)")
        field("custom_name", "Name (e.g. openrouter)")
        field("custom_base", "Base URL (e.g. https://openrouter.ai/api/v1)")
        field("custom_key", "API key(s)", secret = true)
        field("custom_fast", "Fast model")
        field("custom_deep", "Deep model")
        field("custom_vision", "Vision model")

        section("Router")
        field("strategy", "Strategy: auto | round_robin | inferway | nvidia | custom")

        section("Agent")
        val maxSteps = field("max_steps", "Max steps per task (1-100)", number = true).also { it.setText(s.maxSteps.toString()) }
        field("home_url", "Home page")
        val ocr = check("On-device OCR (ML Kit) se pehle screen padho — cloud vision kam use hoga", s.localOcr)
        val cloudSens = check("Login/payment pages ke screenshots bhi cloud VLM ko bhejo (default OFF — privacy)", s.cloudVisionOnSensitive)

        section("Sensitive domain blocklist")
        note("Ek line mein ek pattern: bank.com (domain + subdomains), *.bank (suffix), *netbanking* (contains). Agent in sites par kaam nahi karega.")
        val bl = EditText(this).apply {
            setText(s.blocklist.joinToString("\n")); minLines = 5; gravity = android.view.Gravity.TOP
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            setBackgroundResource(R.drawable.bg_input); setPadding(dp(12), dp(10), dp(12), dp(10))
            setTextColor(ContextCompat.getColor(context, R.color.text))
        }
        col.addView(bl)

        val save = MaterialButton(this).apply { text = "Save" }
        val test = MaterialButton(this, null, com.google.android.material.R.attr.materialButtonOutlinedStyle).apply { text = "Test LLM connection" }
        val clear = MaterialButton(this, null, com.google.android.material.R.attr.materialButtonOutlinedStyle).apply { text = "Saved approvals hatao" }
        for (btn in listOf(save, test, clear)) col.addView(btn, LinearLayout.LayoutParams(-1, dp(52)).apply { topMargin = dp(10) })

        save.setOnClickListener {
            for ((k, e) in fields) {
                val v = e.text.toString().trim()
                if (k.endsWith("_key")) { if (v.isNotEmpty() && !v.contains("•")) s[k] = v } else s[k] = v
            }
            s.maxSteps = maxSteps.text.toString().toIntOrNull() ?: 30
            s.blocklist = bl.text.toString().split('\n')
            s.localOcr = ocr.isChecked
            s.cloudVisionOnSensitive = cloudSens.isChecked
            Toast.makeText(this, "Saved ✓", Toast.LENGTH_SHORT).show()
            finish()
        }
        test.setOnClickListener {
            save.performClick()
            val router = LlmRouter(s.routerConfig())
            lifecycleScope.launch {
                val lines = mutableListOf<String>()
                for (t in listOf(Tier.FAST, Tier.DEEP, Tier.VISION)) {
                    lines += try {
                        val r = router.complete(t, listOf(ChatMessage.user("Reply with exactly: {\"ok\":true}")), jsonMode = false, maxTokens = 20)
                        "✓ ${t.name.lowercase()}: ${r.provider}/${r.model} (${r.latencyMs} ms)"
                    } catch (e: Exception) {
                        "✕ ${t.name.lowercase()}: ${e.message}"
                    }
                }
                AlertDialog.Builder(this@SettingsActivity).setTitle("LLM test").setMessage(lines.joinToString("\n\n")).setPositiveButton("OK", null).show()
            }
        }
        clear.setOnClickListener {
            val n = app.store.clearGrants()
            Toast.makeText(this, "$n saved approvals hataye", Toast.LENGTH_SHORT).show()
        }
    }

    private fun header(t: String) = col.addView(TextView(this).apply {
        text = t; textSize = 22f; setTextColor(ContextCompat.getColor(context, R.color.text)); setTypeface(typeface, android.graphics.Typeface.BOLD)
    })

    private fun section(t: String) = col.addView(TextView(this).apply {
        text = t; textSize = 15f; setPadding(0, dp(22), 0, dp(4))
        setTextColor(ContextCompat.getColor(context, R.color.accent)); setTypeface(typeface, android.graphics.Typeface.BOLD)
    })

    private fun note(t: String) = col.addView(TextView(this).apply {
        text = t; textSize = 13f; setPadding(0, dp(6), 0, dp(6)); setTextColor(ContextCompat.getColor(context, R.color.muted))
    })

    private fun field(key: String, label: String, secret: Boolean = false, number: Boolean = false): EditText {
        col.addView(TextView(this).apply { text = label; textSize = 12f; setPadding(0, dp(8), 0, dp(2)); setTextColor(ContextCompat.getColor(context, R.color.muted)) })
        val e = EditText(this).apply {
            setSingleLine(true)
            inputType = when {
                number -> InputType.TYPE_CLASS_NUMBER
                secret -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
                else -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            }
            setBackgroundResource(R.drawable.bg_input); setPadding(dp(12), dp(10), dp(12), dp(10))
            setTextColor(ContextCompat.getColor(context, R.color.text))
            val cur = app.settings[key]
            if (secret) {
                // Never show a saved key; show a mask with the key count.
                if (cur.isNotEmpty()) hint = "•••• ${cur.split(',').count { it.isNotBlank() }} key saved — naya daalo to replace"
            } else setText(cur)
        }
        col.addView(e, LinearLayout.LayoutParams(-1, -2))
        fields[key] = e
        return e
    }

    private fun check(label: String, value: Boolean): CheckBox {
        val c = CheckBox(this).apply { text = label; isChecked = value; setTextColor(ContextCompat.getColor(context, R.color.text)); setPadding(0, dp(6), 0, dp(6)) }
        col.addView(c)
        return c
    }

    @Suppress("unused")
    private fun gone(v: View) { v.visibility = View.GONE }
}
