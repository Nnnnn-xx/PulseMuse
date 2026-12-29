package com.pulsemuse.android

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.pulsemuse.android.core.CoreBridge
import com.pulsemuse.android.core.InMemorySecureStorage
import com.pulsemuse.android.core.SecureStorage
import com.pulsemuse.core.AppTheme
import com.pulsemuse.core.CoreException
import com.pulsemuse.core.PromptSettings
import com.pulsemuse.core.SyncItems
import com.pulsemuse.core.SyncSettings
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

private const val EXIT_SYNC_TIMEOUT_MS = 3000L

/** Shell state loaded from the Rust core on startup and persisted back on change. */
class AppState(
    private val bridge: CoreBridge,
    val device: DeviceController,
    private val secureStorage: SecureStorage = InMemorySecureStorage(),
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
    private val mainDispatcher: CoroutineDispatcher = Dispatchers.Main.immediate,
) {
    private val scope = CoroutineScope(SupervisorJob() + mainDispatcher)
    private var pendingSync = false

    var theme: AppTheme by mutableStateOf(bridge.readTheme())
        private set

    var themeError: String? by mutableStateOf(null)
        private set

    val coreVersion: String = bridge.coreVersion()

    val configPath: String = bridge.configPath()

    val ai: AiState = AiState(
        bridge,
        onControlApplied = { device.refresh() },
        onDataChanged = { autoSync() },
    )
    var syncSettings: SyncSettings by mutableStateOf(bridge.readSyncSettings())
        private set

    var syncPassword: String by mutableStateOf(secureStorage.readSyncPassword().orEmpty())
        private set

    var promptSettings: PromptSettings by mutableStateOf(bridge.readPromptSettings())
        private set

    var syncStatus: String? by mutableStateOf(null)
        private set

    var syncError: String? by mutableStateOf(null)
        private set

    var syncing: Boolean by mutableStateOf(false)
        private set

    var connectionStatus: String? by mutableStateOf(null)
        private set

    var connectionError: String? by mutableStateOf(null)
        private set

    fun selectTheme(next: AppTheme) {
        try {
            bridge.setTheme(next)
            theme = next
            themeError = null
        } catch (_: CoreException) {
            themeError = "保存主题失败"
        }
    }

    fun saveSyncSettings(url: String, username: String, appPassword: String, items: SyncItems) {
        val next = SyncSettings(
            url = url.trim(),
            username = username.trim(),
            appPassword = appPassword.trim(),
            items = items,
        )
        try {
            bridge.saveSyncSettings(next)
            syncSettings = next
            syncError = null
            autoSync()
        } catch (error: CoreException) {
            syncError = syncErrorMessage(error)
        }
    }

    fun saveSyncPassword(password: String) {
        val trimmed = password.trim()
        if (trimmed.isEmpty()) {
            syncError = "同步密码不能为空"
            return
        }
        secureStorage.writeSyncPassword(trimmed)
        syncPassword = trimmed
        syncError = null
        autoSync()
    }

    fun testConnection(url: String, username: String, appPassword: String) {
        connectionStatus = null
        connectionError = null
        scope.launch {
            val outcome = withContext(ioDispatcher) {
                runCatching { bridge.testWebdavConnection(url.trim(), username.trim(), appPassword.trim()) }
            }
            outcome.onSuccess { connectionStatus = it.ifBlank { "连接成功" } }
                .onFailure { connectionError = syncErrorMessage(it) }
        }
    }

    fun syncNow() {
        requestSync()
    }

    /** 应用启动时触发自动同步；未配置 WebDAV 或同步密码时跳过。 */
    fun onAppStart() {
        autoSync()
    }

    /** 应用退出时同步等待一次同步（带超时），避免进程结束丢失协程。 */
    fun onAppExit() {
        if (syncSettings.url.isBlank() || syncPassword.isBlank()) return
        val password = syncPassword
        val outcome = runBlocking {
            withTimeoutOrNull(EXIT_SYNC_TIMEOUT_MS) {
                withContext(ioDispatcher) { runCatching { bridge.syncNow(password) } }
            }
        } ?: return
        outcome.onSuccess { result ->
            syncStatus = result.message.ifBlank { "同步完成" }
            syncError = null
            promptSettings = bridge.readPromptSettings()
            ai.refreshAfterSync()
        }.onFailure { error ->
            syncError = syncErrorMessage(error)
            syncStatus = null
        }
    }

    /** 立即同步前先保存当前表单中的 WebDAV 配置与同步密码。 */
    fun syncNowWithSettings(
        url: String,
        username: String,
        appPassword: String,
        syncPassword: String,
        items: SyncItems,
    ) {
        val next = SyncSettings(
            url = url.trim(),
            username = username.trim(),
            appPassword = appPassword.trim(),
            items = items,
        )
        try {
            bridge.saveSyncSettings(next)
            syncSettings = next
            syncError = null
        } catch (error: CoreException) {
            syncError = syncErrorMessage(error)
            return
        }
        val trimmedPassword = syncPassword.trim()
        if (trimmedPassword.isEmpty()) {
            syncError = "同步密码不能为空"
            return
        }
        secureStorage.writeSyncPassword(trimmedPassword)
        this.syncPassword = trimmedPassword
        requestSync()
    }

    fun saveSkill(sharedSkill: String, skill: String) {
        try {
            bridge.saveSkill(sharedSkill, skill)
            promptSettings = bridge.readPromptSettings()
            syncError = null
            autoSync()
        } catch (error: CoreException) {
            syncError = syncErrorMessage(error)
        }
    }

    fun resetSkill() {
        saveSkill("", "")
    }

    fun saveSystemPrompt(systemPrompt: String) {
        try {
            bridge.saveSystemPrompt(systemPrompt)
            promptSettings = bridge.readPromptSettings()
            syncError = null
            autoSync()
        } catch (error: CoreException) {
            syncError = syncErrorMessage(error)
        }
    }

    fun resetSystemPrompt() {
        saveSystemPrompt("")
    }

    private fun autoSync() {
        if (syncSettings.url.isBlank() || syncPassword.isBlank()) return
        requestSync()
    }

    private fun requestSync() {
        if (syncing) {
            pendingSync = true
            return
        }
        if (syncPassword.isBlank()) {
            syncError = "请先设置同步密码"
            return
        }
        if (syncSettings.url.isBlank()) {
            syncError = "请先配置 WebDAV 地址"
            return
        }
        syncing = true
        syncError = null
        val password = syncPassword
        scope.launch {
            val outcome = withContext(ioDispatcher) {
                runCatching { bridge.syncNow(password) }
            }
            syncing = false
            outcome.onSuccess { result ->
                syncStatus = result.message.ifBlank { "同步完成" }
                syncError = null
                promptSettings = bridge.readPromptSettings()
                ai.refreshAfterSync()
            }.onFailure { error ->
                syncError = syncErrorMessage(error)
                syncStatus = null
            }
            if (pendingSync) {
                pendingSync = false
                requestSync()
            }
        }
    }

    private fun syncErrorMessage(error: Throwable): String = when (error) {
        is CoreException.Io -> "读写配置失败"
        is CoreException.InvalidJson -> "配置不是有效的 JSON 对象"
        is CoreException.Sync -> error.detail.ifBlank { "同步失败" }
        else -> error.message?.takeIf { it.isNotBlank() } ?: "同步失败"
    }
}
