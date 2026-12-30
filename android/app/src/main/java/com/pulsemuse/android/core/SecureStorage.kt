package com.pulsemuse.android.core

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.KeyStore
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** 同步密码等敏感项的安全存储接缝；测试使用内存实现。 */
interface SecureStorage {
    fun readSecret(name: String): String?
    fun writeSecret(name: String, value: String?)

    fun readSyncPassword(): String? = readSecret(SYNC_PASSWORD_KEY)
    fun writeSyncPassword(password: String?) = writeSecret(SYNC_PASSWORD_KEY, password)

    companion object {
        const val SYNC_PASSWORD_KEY = "sync_password"
    }
}

class InMemorySecureStorage(initial: String? = null) : SecureStorage {
    private val values = mutableMapOf<String, String>()

    init {
        initial?.takeIf { it.isNotEmpty() }?.let { values[SecureStorage.SYNC_PASSWORD_KEY] = it }
    }

    override fun readSecret(name: String): String? = values[name]?.takeIf { it.isNotEmpty() }

    override fun writeSecret(name: String, value: String?) {
        val cleaned = value?.takeIf { it.isNotEmpty() }
        if (cleaned == null) values.remove(name) else values[name] = cleaned
    }
}

/** 使用 Android Keystore 的 AES-GCM 密钥加密敏感项后存入应用私有 SharedPreferences。 */
class KeystoreSecureStorage(context: Context) : SecureStorage {
    private val prefs = context.applicationContext
        .getSharedPreferences("pulsemuse_secure", Context.MODE_PRIVATE)
    private val alias = "pulsemuse_sync_password"
    private val keyStore = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    private fun key(): SecretKey {
        val existing = keyStore.getKey(alias, null) as? SecretKey
        if (existing != null) return existing
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        generator.init(
            KeyGenParameterSpec.Builder(
                alias,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build(),
        )
        return generator.generateKey()
    }

    override fun readSecret(name: String): String? {
        val encoded = prefs.getString(name, null) ?: return null
        return try {
            val bytes = Base64.getDecoder().decode(encoded)
            if (bytes.size <= IV_LENGTH) return null
            val iv = bytes.copyOfRange(0, IV_LENGTH)
            val ciphertext = bytes.copyOfRange(IV_LENGTH, bytes.size)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, iv))
            String(cipher.doFinal(ciphertext), Charsets.UTF_8)
        } catch (_: Exception) {
            null
        }
    }

    override fun writeSecret(name: String, value: String?) {
        if (value.isNullOrEmpty()) {
            prefs.edit().remove(name).apply()
            return
        }
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val iv = cipher.iv
        val ciphertext = cipher.doFinal(value.toByteArray(Charsets.UTF_8))
        val combined = iv + ciphertext
        prefs.edit().putString(name, Base64.getEncoder().encodeToString(combined)).apply()
    }

    private companion object {
        const val IV_LENGTH = 12
    }
}
