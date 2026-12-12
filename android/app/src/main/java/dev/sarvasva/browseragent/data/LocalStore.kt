package dev.sarvasva.browseragent.data

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import android.util.Base64
import dev.sarvasva.browseragent.core.ApprovalCategory
import dev.sarvasva.browseragent.core.Grant
import dev.sarvasva.browseragent.core.Ledger
import dev.sarvasva.browseragent.core.Screenshot
import dev.sarvasva.browseragent.core.SessionStatus
import dev.sarvasva.browseragent.core.StepRecord
import java.io.File

/** App-private SQLite step ledger + screenshots in filesDir. Nothing leaves the phone. */
class LocalStore(private val ctx: Context) : SQLiteOpenHelper(ctx, "agent.db", null, 1), Ledger {

    override fun onConfigure(db: SQLiteDatabase) {
        db.setForeignKeyConstraintsEnabled(true)
    }

    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL(
            """CREATE TABLE browser_sessions (id TEXT PRIMARY KEY, client TEXT NOT NULL DEFAULT 'ANDROID', goal TEXT NOT NULL,
               status TEXT NOT NULL DEFAULT 'RUNNING', site_host TEXT, summary TEXT, steps_used INTEGER NOT NULL DEFAULT 0,
               max_steps INTEGER NOT NULL DEFAULT 30, tokens_used INTEGER NOT NULL DEFAULT 0,
               created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL)""",
        )
        db.execSQL(
            """CREATE TABLE browser_steps (id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES browser_sessions(id) ON DELETE CASCADE,
               seq INTEGER NOT NULL, action TEXT NOT NULL, target_ref TEXT, description TEXT, thought TEXT, url TEXT, provider TEXT,
               model TEXT, key_label TEXT, tokens INTEGER, approval TEXT NOT NULL, ok INTEGER NOT NULL, result TEXT, screenshot TEXT,
               created_at INTEGER NOT NULL, UNIQUE(session_id, seq))""",
        )
        db.execSQL("CREATE TABLE approval_grants (category TEXT NOT NULL, host TEXT NOT NULL DEFAULT '', PRIMARY KEY(category, host))")
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) {}

    fun createSession(id: String, goal: String, maxSteps: Int) {
        val now = System.currentTimeMillis()
        writableDatabase.insert("browser_sessions", null, ContentValues().apply {
            put("id", id); put("goal", goal); put("max_steps", maxSteps); put("created_at", now); put("updated_at", now)
        })
    }

    fun failOrphans() {
        writableDatabase.execSQL(
            "UPDATE browser_sessions SET status='FAILED', summary=IFNULL(summary,'App band ho gaya tha') WHERE status IN ('RUNNING','WAITING_APPROVAL','WAITING_USER')",
        )
    }

    data class SessionRow(val id: String, val goal: String, val status: String, val host: String?, val summary: String?,
                          val steps: Int, val maxSteps: Int, val tokens: Int, val createdAt: Long)

    data class StepRow(val seq: Int, val action: String, val description: String, val thought: String, val url: String?,
                       val model: String?, val keyLabel: String?, val tokens: Int, val approval: String, val ok: Boolean,
                       val result: String?, val screenshot: String?)

    fun sessions(query: String = "", limit: Int = 200): List<SessionRow> {
        val like = "%$query%"
        readableDatabase.rawQuery(
            "SELECT id,goal,status,site_host,summary,steps_used,max_steps,tokens_used,created_at FROM browser_sessions " +
                "WHERE goal LIKE ? OR IFNULL(site_host,'') LIKE ? ORDER BY created_at DESC LIMIT ?",
            arrayOf(like, like, limit.toString()),
        ).use { c ->
            val out = mutableListOf<SessionRow>()
            while (c.moveToNext()) out += SessionRow(c.getString(0), c.getString(1), c.getString(2), c.getString(3), c.getString(4),
                c.getInt(5), c.getInt(6), c.getInt(7), c.getLong(8))
            return out
        }
    }

    fun steps(sessionId: String): List<StepRow> {
        readableDatabase.rawQuery(
            "SELECT seq,action,description,thought,url,model,key_label,tokens,approval,ok,result,screenshot FROM browser_steps WHERE session_id=? ORDER BY seq",
            arrayOf(sessionId),
        ).use { c ->
            val out = mutableListOf<StepRow>()
            while (c.moveToNext()) out += StepRow(c.getInt(0), c.getString(1), c.getString(2) ?: "", c.getString(3) ?: "", c.getString(4),
                c.getString(5), c.getString(6), c.getInt(7), c.getString(8), c.getInt(9) != 0, c.getString(10), c.getString(11))
            return out
        }
    }

    fun deleteSession(id: String) {
        writableDatabase.delete("browser_sessions", "id=?", arrayOf(id))
        File(ctx.filesDir, "shots/$id").deleteRecursively()
    }

    fun screenshotFile(rel: String): File? = if (rel.contains("..")) null else File(ctx.filesDir, "shots/$rel")

    fun grants(): List<Grant> {
        readableDatabase.rawQuery("SELECT category, host FROM approval_grants", null).use { c ->
            val out = mutableListOf<Grant>()
            while (c.moveToNext()) {
                val cat = ApprovalCategory.parse(c.getString(0)) ?: continue
                out += Grant(cat, c.getString(1).ifEmpty { null })
            }
            return out
        }
    }

    fun clearGrants() = writableDatabase.delete("approval_grants", null, null)

    // ---- Ledger ----
    override fun appendStep(sessionId: String, rec: StepRecord) {
        writableDatabase.insertWithOnConflict("browser_steps", null, ContentValues().apply {
            put("id", rec.stepId); put("session_id", sessionId); put("seq", rec.seq); put("action", rec.action)
            put("target_ref", rec.targetRef); put("description", rec.description); put("thought", rec.thought); put("url", rec.url)
            put("provider", rec.provider); put("model", rec.model); put("key_label", rec.keyLabel); put("tokens", rec.tokens)
            put("approval", rec.approval); put("ok", if (rec.ok) 1 else 0); put("result", rec.result); put("screenshot", rec.screenshot)
            put("created_at", System.currentTimeMillis())
        }, SQLiteDatabase.CONFLICT_IGNORE)
    }

    override fun saveScreenshot(sessionId: String, seq: Int, shot: Screenshot): String? = try {
        val rel = "$sessionId/%04d.jpg".format(seq)
        val f = File(ctx.filesDir, "shots/$rel")
        f.parentFile?.mkdirs()
        f.writeBytes(Base64.decode(shot.base64, Base64.DEFAULT))
        rel
    } catch (_: Exception) { null }

    override fun updateSession(sessionId: String, status: SessionStatus, stepsUsed: Int, tokensUsed: Int, summary: String?, host: String?) {
        writableDatabase.execSQL(
            "UPDATE browser_sessions SET status=?, steps_used=?, tokens_used=?, summary=COALESCE(?, summary), site_host=COALESCE(?, site_host), updated_at=? WHERE id=?",
            arrayOf<Any?>(status.name, stepsUsed, tokensUsed, summary, host, System.currentTimeMillis(), sessionId),
        )
    }

    override fun saveGrant(g: Grant) {
        writableDatabase.insertWithOnConflict("approval_grants", null, ContentValues().apply {
            put("category", g.category.name); put("host", g.host ?: "")
        }, SQLiteDatabase.CONFLICT_IGNORE)
    }
}
