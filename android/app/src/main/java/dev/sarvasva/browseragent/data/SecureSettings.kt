package dev.sarvasva.browseragent.data

import android.content.Context
import android.content.SharedPreferences
import androidx.security.crypto.EncryptedSharedPreferences
import androidx.security.crypto.MasterKey
import dev.sarvasva.browseragent.core.Policy
import dev.sarvasva.browseragent.core.ProviderConfig
import dev.sarvasva.browseragent.core.RouterConfig

/**
 * API keys + settings in Android Keystore-backed EncryptedSharedPreferences
 * (Part 3 §12: no .env on the phone). Keys are never logged or exported.
 */
class SecureSettings(ctx: Context) {
    private val prefs: SharedPreferences = try {
        val key = MasterKey.Builder(ctx).setKeyScheme(MasterKey.KeyScheme.AES256_GCM).build()
        EncryptedSharedPreferences.create(
            ctx, "secure_settings", key,
            EncryptedSharedPreferences.PrefKeyEncryptionScheme.AES256_SIV,
            EncryptedSharedPreferences.PrefValueEncryptionScheme.AES256_GCM,
        )
    } catch (e: Exception) {
        // Keystore broken (rare OEM bug): refuse to silently store keys in plain text.
        throw IllegalStateException("Android Keystore unavailable: ${e.message}", e)
    }

    operator fun get(k: String): String = prefs.getString(k, null) ?: DEFAULTS[k] ?: ""
    operator fun set(k: String, v: String) = prefs.edit().putString(k, v.trim()).apply()

    var maxSteps: Int
        get() = get("max_steps").toIntOrNull()?.coerceIn(1, 100) ?: 30
        set(v) = set("max_steps", v.toString())

    var blocklist: List<String>
        get() = (prefs.getString("blocklist", null)?.split('\n') ?: Policy.DEFAULT_BLOCKLIST).map { it.trim() }.filter { it.isNotEmpty() }
        set(v) = prefs.edit().putString("blocklist", v.joinToString("\n")).apply()

    var cloudVisionOnSensitive: Boolean
        get() = prefs.getBoolean("cloud_vision_sensitive", false)
        set(v) = prefs.edit().putBoolean("cloud_vision_sensitive", v).apply()

    var localOcr: Boolean
        get() = prefs.getBoolean("local_ocr", true)
        set(v) = prefs.edit().putBoolean("local_ocr", v).apply()

    var homeUrl: String
        get() = get("home_url")
        set(v) = set("home_url", v)

    private fun keys(k: String) = get(k).split(',').map { it.trim() }.filter { it.isNotEmpty() }

    fun routerConfig(): RouterConfig {
        val ps = mutableListOf<ProviderConfig>()
        keys("inferway_key").takeIf { it.isNotEmpty() }?.let {
            ps += ProviderConfig("inferway", get("inferway_base"), it, get("inferway_fast").ifEmpty { null }, null, get("inferway_vision").ifEmpty { null })
        }
        keys("nvidia_key").takeIf { it.isNotEmpty() }?.let {
            ps += ProviderConfig("nvidia", get("nvidia_base"), it, null, get("nvidia_deep").ifEmpty { null }, get("nvidia_vision").ifEmpty { null })
        }
        if (get("custom_base").isNotEmpty()) {
            val k = keys("custom_key").ifEmpty { listOf("") }
            ps += ProviderConfig(get("custom_name").ifEmpty { "custom" }, get("custom_base"), k,
                get("custom_fast").ifEmpty { null }, get("custom_deep").ifEmpty { null }, get("custom_vision").ifEmpty { null })
        }
        return RouterConfig(ps, strategy = get("strategy").ifEmpty { "auto" })
    }

    companion object {
        val DEFAULTS = mapOf(
            "inferway_base" to "https://api.inferway.ai/v1",
            "inferway_fast" to "qwen/qwen4-35b-a3b",
            "inferway_vision" to "qwen/qwen4-35b-a3b",
            "nvidia_base" to "https://integrate.api.nvidia.com/v1",
            "nvidia_deep" to "meta/llama-3.3-70b-instruct",
            "nvidia_vision" to "qwen/qwen2.5-vl-72b-instruct",
            "strategy" to "auto",
            "home_url" to "https://www.google.com",
        )
    }
}
