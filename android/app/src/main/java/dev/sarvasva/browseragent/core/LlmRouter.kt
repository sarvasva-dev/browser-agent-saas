package dev.sarvasva.browseragent.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.TimeUnit

// LLM auto-switcher + key pool (Part 3 §10) — mirror of agent-core llm.rs.
// Phone talks HTTPS directly to the provider; no laptop/backend in between.

enum class Tier { FAST, DEEP, VISION }

data class ProviderConfig(
    val name: String,
    val baseUrl: String,
    val keys: List<String>,
    val fastModel: String?,
    val deepModel: String?,
    val visionModel: String?,
) {
    fun modelFor(t: Tier): String? = when (t) {
        Tier.FAST -> fastModel ?: deepModel
        Tier.DEEP -> deepModel ?: fastModel
        Tier.VISION -> visionModel
    }?.takeIf { it.isNotBlank() }
}

data class RouterConfig(
    val providers: List<ProviderConfig>,
    val strategy: String = "auto", // auto | round_robin | <provider name>
    val autoFallback: Boolean = true,
    val fastTokenLimit: Int = 2500,
    val timeoutMs: Long = 30_000,
    val temperature: Double = 0.1,
    val maxTokens: Int = 800,
)

class ChatMessage(val role: String, val content: Any) {
    fun toJson(): JSONObject = JSONObject().put("role", role).put("content", content)

    companion object {
        fun system(s: String) = ChatMessage("system", s)
        fun user(s: String) = ChatMessage("user", s)
        fun userWithImage(text: String, mime: String, b64: String) = ChatMessage(
            "user",
            JSONArray()
                .put(JSONObject().put("type", "text").put("text", text))
                .put(JSONObject().put("type", "image_url").put("image_url", JSONObject().put("url", "data:$mime;base64,$b64"))),
        )
    }
}

data class LlmResponse(val content: String, val provider: String, val model: String, val keyLabel: String, val tokens: Int, val latencyMs: Long)

class LlmException(message: String, val coolingDownSec: Long? = null, val notConfigured: Boolean = false) : Exception(message)

interface LlmClient {
    suspend fun complete(tier: Tier, messages: List<ChatMessage>, jsonMode: Boolean, maxTokens: Int? = null): LlmResponse
}

class LlmRouter(private val cfg: RouterConfig) : LlmClient {
    private val http = OkHttpClient.Builder()
        .callTimeout(cfg.timeoutMs, TimeUnit.MILLISECONDS)
        .readTimeout(cfg.timeoutMs, TimeUnit.MILLISECONDS)
        .build()
    private val cooldown = HashMap<String, Pair<Long, Int>>() // label -> (untilMillis, strikes)
    private var rr = 0

    val isConfigured get() = cfg.providers.isNotEmpty()
    val hasVision get() = cfg.providers.any { it.modelFor(Tier.VISION) != null }
    val fastTokenLimit get() = cfg.fastTokenLimit

    private fun preference(t: Tier) = when (t) {
        Tier.FAST -> listOf("inferway", "custom", "nvidia")
        Tier.DEEP -> listOf("nvidia", "custom", "inferway")
        Tier.VISION -> listOf("nvidia", "inferway", "custom")
    }

    private fun candidates(t: Tier): List<Pair<ProviderConfig, String>> {
        var ps = cfg.providers
        ps = when (cfg.strategy) {
            "auto" -> ps.sortedBy { p -> preference(t).indexOf(p.name).let { if (it < 0) 1 else it } }
            "round_robin" -> { rr++; if (ps.isEmpty()) ps else ps.drop(rr % ps.size) + ps.take(rr % ps.size) }
            else -> ps.sortedBy { if (it.name == cfg.strategy) 0 else 1 }
        }
        val out = ps.mapNotNull { p -> p.modelFor(t)?.let { p to it } }
        return if (cfg.autoFallback) out else out.take(1)
    }

    @Synchronized private fun waitFor(label: String): Long? {
        val (until, _) = cooldown[label] ?: return null
        val now = System.currentTimeMillis()
        return if (until > now) (until - now) / 1000 + 1 else null
    }

    @Synchronized private fun cool(label: String, retryAfter: Long?) {
        val strikes = (cooldown[label]?.second ?: 0) + 1
        val secs = retryAfter ?: minOf(5L shl minOf(strikes, 6), 300L)
        cooldown[label] = (System.currentTimeMillis() + secs * 1000) to strikes
    }

    @Synchronized private fun clear(label: String) { cooldown.remove(label) }

    override suspend fun complete(tier: Tier, messages: List<ChatMessage>, jsonMode: Boolean, maxTokens: Int?): LlmResponse =
        withContext(Dispatchers.IO) {
            val cands = candidates(tier)
            if (cands.isEmpty()) throw LlmException("No LLM provider for ${tier.name.lowercase()} — Settings mein API key aur model daalo.", notConfigured = true)
            var lastErr = ""
            var minWait: Long? = null
            for ((p, model) in cands) {
                p.keys.forEachIndexed { ki, key ->
                    val label = "${p.name}#${ki + 1}"
                    waitFor(label)?.let { w -> minWait = minOf(minWait ?: w, w); return@forEachIndexed }
                    var json = jsonMode
                    var attempts = 0
                    while (true) {
                        val t0 = System.currentTimeMillis()
                        val body = JSONObject()
                            .put("model", model)
                            .put("messages", JSONArray(messages.map { it.toJson() }))
                            .put("temperature", cfg.temperature)
                            .put("max_tokens", maxTokens ?: cfg.maxTokens)
                            .put("stream", false)
                        if (json) body.put("response_format", JSONObject().put("type", "json_object"))
                        val rb = Request.Builder()
                            .url(p.baseUrl.trimEnd('/') + "/chat/completions")
                            .post(body.toString().toRequestBody("application/json".toMediaType()))
                        if (key.isNotEmpty()) rb.header("Authorization", "Bearer $key")
                        val resp = try {
                            http.newCall(rb.build()).execute()
                        } catch (e: Exception) {
                            cool(label, null); lastErr = "${p.name}: ${e.message}"; break
                        }
                        resp.use { r ->
                            val txt = r.body?.string().orEmpty()
                            val code = r.code
                            when {
                                code == 429 || code == 402 || code >= 500 -> {
                                    cool(label, r.header("Retry-After")?.toLongOrNull()); lastErr = "$label: HTTP $code"
                                }
                                code == 401 || code == 403 -> { cool(label, 3600); lastErr = "$label key rejected (HTTP $code)" }
                                !r.isSuccessful -> {
                                    if (json) { json = false; return@use null } // retry without response_format
                                    attempts++; lastErr = "$label: HTTP $code ${txt.trunc(200)}"
                                    if (attempts <= 2) return@use null
                                }
                                else -> {
                                    val o = JSONObject(txt)
                                    val content = o.optJSONArray("choices")?.optJSONObject(0)?.optJSONObject("message")?.optString("content").orEmpty()
                                    val tokens = o.optJSONObject("usage")?.optInt("total_tokens") ?: 0
                                    clear(label)
                                    return@withContext LlmResponse(content, p.name, model, label, tokens, System.currentTimeMillis() - t0)
                                }
                            }
                            Unit
                        } ?: continue
                        break
                    }
                }
            }
            if (lastErr.isEmpty() && minWait != null) throw LlmException("Saari API keys rate-limited hain", coolingDownSec = minWait)
            throw LlmException("LLM request failed: $lastErr")
        }
}
