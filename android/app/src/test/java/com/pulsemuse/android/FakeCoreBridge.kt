package com.pulsemuse.android

import com.pulsemuse.android.core.CoreBridge
import com.pulsemuse.core.AppTheme
import com.pulsemuse.core.CoreException
import com.pulsemuse.core.PromptSettings
import com.pulsemuse.core.SavedDevice
import com.pulsemuse.core.SyncItems
import com.pulsemuse.core.SyncResult
import com.pulsemuse.core.SyncSettings

class FakeCoreBridge(initialTheme: AppTheme = AppTheme.SYSTEM) : CoreBridge {
    var savedTheme: AppTheme = initialTheme
    var configJson: String = "{}"
    var failSave: Boolean = false
    var savedDevice: SavedDevice = SavedDevice(null, "TF-ROCK")

    var syncSettings: SyncSettings = SyncSettings(
        url = "",
        username = "",
        appPassword = "",
        items = SyncItems(
            skill = true,
            systemPrompt = true,
            personas = false,
            worldbooks = false,
            userCards = false,
            sessions = false,
            modelConfig = false,
        ),
    )
    var promptSettings: PromptSettings = PromptSettings(
        sharedSkill = "默认共享控制规则",
        skill = "默认设备控制规则",
        systemPrompt = "默认系统提示词",
        defaultSharedSkill = "默认共享控制规则",
        defaultSkill = "默认设备控制规则",
        defaultSystemPrompt = "默认系统提示词",
    )
    var syncResult: SyncResult = SyncResult(
        pushed = emptyList(),
        pulled = emptyList(),
        conflicts = emptyList(),
        deletedLocal = emptyList(),
        deletedRemote = emptyList(),
        message = "同步完成",
    )
    var syncError: CoreException? = null
    var connectionResult: String = "连接成功"
    var connectionError: CoreException? = null
    var syncCalls: Int = 0
    var lastSyncPassword: String? = null
    var savedSkill: Pair<String, String>? = null
    var savedSystemPrompt: String? = null

    override fun coreVersion(): String = "0.1.0"

    override fun configPath(): String = "/data/user/0/com.pulsemuse.android/files/config.json"

    override fun loadConfigJson(): String = configJson

    override fun updateConfigJson(patchJson: String) {
        configJson = patchJson
    }

    override fun readTheme(): AppTheme = savedTheme

    override fun setTheme(theme: AppTheme) {
        if (failSave) throw CoreException.Io()
        savedTheme = theme
        configJson = """{"appearance":{"theme":"${theme.name.lowercase()}"}}"""
    }

    override fun readDeviceSelection(): SavedDevice = savedDevice

    override fun saveDeviceSelection(address: String?, name: String) {
        savedDevice = SavedDevice(address, name)
    }

    override fun readSyncSettings(): SyncSettings = syncSettings

    override fun saveSyncSettings(settings: SyncSettings) {
        syncSettings = settings
    }

    override fun testWebdavConnection(url: String, username: String, appPassword: String): String {
        connectionError?.let { throw it }
        return connectionResult
    }

    override fun syncNow(syncPassword: String): SyncResult {
        syncCalls++
        lastSyncPassword = syncPassword
        syncError?.let { throw it }
        return syncResult
    }

    override fun readPromptSettings(): PromptSettings = promptSettings

    override fun saveSkill(sharedSkill: String, skill: String) {
        savedSkill = sharedSkill to skill
        promptSettings = promptSettings.copy(
            sharedSkill = sharedSkill.ifBlank { promptSettings.defaultSharedSkill },
            skill = skill.ifBlank { promptSettings.defaultSkill },
        )
    }

    override fun saveSystemPrompt(systemPrompt: String) {
        savedSystemPrompt = systemPrompt
        promptSettings = promptSettings.copy(
            systemPrompt = systemPrompt.ifBlank { promptSettings.defaultSystemPrompt },
        )
    }
}
