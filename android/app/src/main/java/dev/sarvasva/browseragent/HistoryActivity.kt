package dev.sarvasva.browseragent

import android.graphics.BitmapFactory
import android.os.Bundle
import android.text.format.DateUtils
import android.view.View
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import androidx.core.widget.doAfterTextChanged
import dev.sarvasva.browseragent.data.LocalStore

/** S10 History + session detail (steps, approvals, screenshots) — all local. */
class HistoryActivity : AppCompatActivity() {
    private val app get() = application as App
    private lateinit var list: LinearLayout
    private fun dp(v: Int) = (v * resources.displayMetrics.density).toInt()
    private fun color(id: Int) = ContextCompat.getColor(this, id)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL; fitsSystemWindows = true; setBackgroundColor(color(R.color.bg))
            setPadding(dp(16), dp(16), dp(16), 0)
        }
        root.addView(TextView(this).apply { text = "History"; textSize = 22f; setTextColor(color(R.color.text)); setTypeface(typeface, android.graphics.Typeface.BOLD) })
        val search = EditText(this).apply {
            hint = "🔍 Search…"; setSingleLine(true); setBackgroundResource(R.drawable.bg_input)
            setPadding(dp(12), dp(10), dp(12), dp(10)); setTextColor(color(R.color.text)); setHintTextColor(color(R.color.muted))
        }
        root.addView(search, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(10); bottomMargin = dp(10) })
        val scroll = ScrollView(this)
        list = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        scroll.addView(list)
        root.addView(scroll, LinearLayout.LayoutParams(-1, 0, 1f))
        setContentView(root)
        search.doAfterTextChanged { load(it.toString()) }
        load("")
    }

    private fun icon(s: String) = when (s) { "DONE" -> "✓"; "FAILED" -> "✕"; "TAKEN_OVER" -> "👁"; "STOPPED" -> "■"; else -> "●" }

    private fun load(q: String) {
        list.removeAllViews()
        val rows = app.store.sessions(q)
        if (rows.isEmpty()) {
            list.addView(TextView(this).apply { text = "Abhi tak koi task nahi."; setTextColor(color(R.color.muted)) })
            return
        }
        for (r in rows) {
            val item = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL; setBackgroundResource(R.drawable.bg_chip); setPadding(dp(14), dp(12), dp(14), dp(12))
                isClickable = true; setOnClickListener { detail(r) }
                setOnLongClickListener {
                    AlertDialog.Builder(context).setMessage("Ye session delete karein?").setPositiveButton("Delete") { _, _ ->
                        app.store.deleteSession(r.id); load(q)
                    }.setNegativeButton("Cancel", null).show(); true
                }
            }
            item.addView(TextView(this).apply {
                text = "${icon(r.status)}  ${r.goal}"; maxLines = 2; setTextColor(color(R.color.text)); textSize = 15f
            })
            item.addView(TextView(this).apply {
                text = "${r.host ?: "—"} · ${DateUtils.getRelativeTimeSpanString(r.createdAt)} · ${r.steps} steps"
                setTextColor(color(R.color.muted)); textSize = 12f
            })
            list.addView(item, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
        }
    }

    private fun detail(r: LocalStore.SessionRow) {
        val box = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(dp(20), dp(8), dp(20), dp(8)) }
        box.addView(TextView(this).apply {
            text = "${r.status} · ${r.steps}/${r.maxSteps} steps · ${r.tokens} tokens\n\n${r.summary ?: ""}"
            setTextColor(color(R.color.text)); setTextIsSelectable(true)
        })
        for (s in app.store.steps(r.id)) {
            box.addView(TextView(this).apply {
                val appr = if (s.approval != "NOT_REQUIRED") "  [${s.approval}]" else ""
                text = "\n${if (s.ok) "✓" else "✕"} ${s.seq}. ${s.description}$appr\n${s.thought}\n${s.model ?: ""} ${s.keyLabel ?: ""} · ${s.result ?: ""}"
                setTextColor(color(R.color.text)); textSize = 13f
            })
            s.screenshot?.let { rel ->
                app.store.screenshotFile(rel)?.takeIf { it.exists() }?.let { f ->
                    box.addView(ImageView(this).apply {
                        setImageBitmap(BitmapFactory.decodeFile(f.path)); adjustViewBounds = true
                    }, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(6) })
                }
            }
        }
        val scroll = ScrollView(this).apply { addView(box) }
        AlertDialog.Builder(this).setTitle(r.goal).setView(scroll).setPositiveButton("OK", null).show()
    }

    @Suppress("unused")
    private fun hide(v: View) { v.visibility = View.GONE }
}
