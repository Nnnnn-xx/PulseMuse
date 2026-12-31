package com.pulsemuse.android

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.pulsemuse.android.core.CoreBridge
import com.pulsemuse.android.core.InMemorySecureStorage
import com.pulsemuse.android.core.SecureStorage
import com.pulsemuse.android.ui.AccentChoice
import org.json.JSONObject
import com.pulsemuse.core.AppTheme
import com.pulsemuse.core.CoreException
import com.pulsemuse.core.PromptSettings
import com.pulsemuse.core.SyncItems
import com.pulsemuse.core.SyncSettings
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private fun readAccent(bridge: CoreBridge): AccentChoice {
    return try {
        val root = JSONObject(bridge.loadConfigJson())
        AccentChoice.parse(root.optJSONObject("appearance")?.optString("accent"))
    } catch (_: Exception) {
        AccentChoice.PINK
    }
}

/** Shell state loaded from the Rust core on startup and persisted back on change. */
class AppState(
    private val bridge: CoreBridge,
    val device: DeviceController,
    private val secureStorage: SecureStorage = InMemorySecureStorage(),
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
    private val mainDispatcher: CoroutineDispatcher = Dispatchers.Main.immediate,
) {
    private val scope = CoroutineScope(SupervisorJob() + mainDispatcher)

    private enum class SyncAction { Merge, Upload, Download }

    var theme: AppTheme by mutableStateOf(bridge.readTheme())
        private set

    var accent: AccentChoice by mutableStateOf(readAccent(bridge))
        private set

    var aiDraftInput: String by mutableStateOf("")

    var heartbeatOn: Boolean by mutableStateOf(false)
        private set

    var heartbeatError: String? by mutableStateOf(null)
        private set

    private var heartbeatJob: Job? = null
    private var heartbeatSent = false

    var themeError: String? by mutableStateOf(null)
        private set

    var accentError: String? by mutableStateOf(null)
        private set

    val coreVersion: String = bridge.coreVersion()

    val configPath: String = bridge.configPath()

    val ai: AiState = AiState(
        bridge,
        onControlApplied = { device.refresh() },
        onDataChanged = {},
    )
    var syncSettings: SyncSettings by mutableStateOf(bridge.readSyncSettings())
        private set

    var syncPassword: String by mutableStateOf(secureStorage.readSyncPassword().orEmpty())
        private set

    var promptSettings: PromptSettings by mutableStateOf(bridge.readPromptSettings())
        private set

    fun refreshPromptSettings() {
        promptSettings = bridge.readPromptSettings()
    }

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

    fun selectAccent(next: AccentChoice) {
        try {
            val patch = JSONObject()
                .put("appearance", JSONObject().put("accent", next.value))
                .toString()
            bridge.updateConfigJson(patch)
            accent = next
            accentError = null
        } catch (_: Exception) {
            accentError = "保存主题色失败"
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

    /** 立即同步前先保存当前表单中的 WebDAV 配置与同步密码。 */
    fun syncNowWithSettings(
        url: String,
        username: String,
        appPassword: String,
        syncPassword: String,
        items: SyncItems,
    ) = syncWithSettings(url, username, appPassword, syncPassword, items, SyncAction.Merge)

    fun uploadWithSettings(
        url: String,
        username: String,
        appPassword: String,
        syncPassword: String,
        items: SyncItems,
    ) = syncWithSettings(url, username, appPassword, syncPassword, items, SyncAction.Upload)

    fun downloadWithSettings(
        url: String,
        username: String,
        appPassword: String,
        syncPassword: String,
        items: SyncItems,
    ) = syncWithSettings(url, username, appPassword, syncPassword, items, SyncAction.Download)

    private fun syncWithSettings(
        url: String,
        username: String,
        appPassword: String,
        syncPassword: String,
        items: SyncItems,
        action: SyncAction,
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
        requestSync(action)
    }

    fun saveControlLimits(minLevel: Long, minSeconds: Double, heartbeatLevel: Long) {
        try {
            bridge.saveControlLimits(minLevel, minSeconds, heartbeatLevel)
            promptSettings = bridge.readPromptSettings()
            syncError = null
        } catch (error: CoreException) {
            syncError = syncErrorMessage(error)
        }
    }

    private fun configuredHeartbeatLevel(): Int =
        promptSettings.heartbeatLevel.toInt().coerceIn(0, 100)

    fun heartbeatFollowsManual(): Boolean {
        val configured = configuredHeartbeatLevel()
        return device.state.running == true && device.state.intensity > configured
    }

    fun heartbeatDisplayLevel(): Int {
        val configured = configuredHeartbeatLevel()
        return if (heartbeatFollowsManual()) device.state.intensity else configured
    }

    fun toggleHeartbeat() {
        if (heartbeatOn) {
            stopHeartbeat()
            return
        }
        if (heartbeatFollowsManual()) {
            heartbeatError = null
            device.stop()
            return
        }
        startHeartbeat()
    }

    private fun startHeartbeat() {
        if (!device.state.connected) {
            heartbeatError = "未连接设备"
            return
        }
        heartbeatError = null
        heartbeatOn = true
        heartbeatJob?.cancel()
        heartbeatJob = scope.launch {
            while (isActive && heartbeatOn) {
                if (device.state.connected && !device.state.soundOn && !device.state.wave.active) {
                    val configured = configuredHeartbeatLevel()
                    val manualAbove = device.state.running == true && device.state.intensity > configured
                    if (!manualAbove) {
                        device.setIntensity(configured)
                        heartbeatSent = true
                    }
                }
                delay(15_000)
            }
        }
    }

    fun stopHeartbeat(sendStop: Boolean = true) {
        heartbeatOn = false
        heartbeatError = null
        heartbeatJob?.cancel()
        heartbeatJob = null
        val hadSent = heartbeatSent
        heartbeatSent = false
        if (sendStop && hadSent && !device.state.soundOn && !device.state.wave.active) {
            device.stop()
        }
    }

    fun stopDevice() {
        stopHeartbeat(sendStop = false)
        device.stop()
    }

    fun saveSharedSkill(sharedSkill: String) {
        try {
            bridge.saveSharedSkill(sharedSkill)
            promptSettings = bridge.readPromptSettings()
            syncError = null
        } catch (error: CoreException) {
            syncError = syncErrorMessage(error)
        }
    }

    fun saveDeviceSkill(kind: String, skill: String) {
        try {
            bridge.saveDeviceSkill(kind, skill)
            promptSettings = bridge.readPromptSettings()
            syncError = null
        } catch (error: CoreException) {
            syncError = syncErrorMessage(error)
        }
    }

    fun resetSharedSkill() {
        try {
            bridge.resetSharedSkill()
            promptSettings = bridge.readPromptSettings()
            syncError = null
        } catch (error: CoreException) {
            syncError = syncErrorMessage(error)
        }
    }

    fun resetDeviceSkill(kind: String) {
        try {
            bridge.resetDeviceSkill(kind)
            promptSettings = bridge.readPromptSettings()
            syncError = null
        } catch (error: CoreException) {
            syncError = syncErrorMessage(error)
        }
    }

    fun saveSkill(sharedSkill: String, skill: String) {
        try {
            bridge.saveSkill(sharedSkill, skill)
            promptSettings = bridge.readPromptSettings()
            syncError = null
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
        } catch (error: CoreException) {
            syncError = syncErrorMessage(error)
        }
    }

    fun resetSystemPrompt() {
        saveSystemPrompt("")
    }

    private fun requestSync(action: SyncAction) {
        if (syncing) return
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
                runCatching {
                    when (action) {
                        SyncAction.Merge -> bridge.syncNow(password)
                        SyncAction.Upload -> bridge.syncUpload(password)
                        SyncAction.Download -> bridge.syncDownload(password)
                    }
                }
            }
            syncing = false
            outcome.onSuccess { result ->
                syncStatus = result.message.ifBlank { "完成" }
                syncError = null
                promptSettings = bridge.readPromptSettings()
                ai.refreshAfterSync()
            }.onFailure { error ->
                syncError = syncErrorMessage(error)
                syncStatus = null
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
