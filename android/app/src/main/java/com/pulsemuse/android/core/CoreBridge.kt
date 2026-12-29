package com.pulsemuse.android.core

import com.pulsemuse.core.AppTheme
import com.pulsemuse.core.PromptSettings
import com.pulsemuse.core.SavedDevice
import com.pulsemuse.core.SyncResult
import com.pulsemuse.core.SyncSettings
import com.pulsemuse.core.configPath as ffiConfigPath
import com.pulsemuse.core.coreVersion as ffiCoreVersion
import com.pulsemuse.core.loadConfigJson as ffiLoadConfigJson
import com.pulsemuse.core.readDeviceSelection as ffiReadDeviceSelection
import com.pulsemuse.core.readPromptSettings as ffiReadPromptSettings
import com.pulsemuse.core.readSyncSettings as ffiReadSyncSettings
import com.pulsemuse.core.readTheme as ffiReadTheme
import com.pulsemuse.core.saveDeviceSelection as ffiSaveDeviceSelection
import com.pulsemuse.core.saveSkill as ffiSaveSkill
import com.pulsemuse.core.saveSyncSettings as ffiSaveSyncSettings
import com.pulsemuse.core.saveSystemPrompt as ffiSaveSystemPrompt
import com.pulsemuse.core.setTheme as ffiSetTheme
import com.pulsemuse.core.syncNow as ffiSyncNow
import com.pulsemuse.core.testWebdavConnection as ffiTestWebdavConnection
import com.pulsemuse.core.updateConfigJson as ffiUpdateConfigJson

/** Kotlin seam over the Rust core; tests substitute a fake implementation. */
interface CoreBridge {
    fun coreVersion(): String
    fun configPath(): String
    fun loadConfigJson(): String
    fun updateConfigJson(patchJson: String)
    fun readTheme(): AppTheme
    fun setTheme(theme: AppTheme)
    fun readDeviceSelection(): SavedDevice
    fun saveDeviceSelection(address: String?, name: String)
    fun readSyncSettings(): SyncSettings
    fun saveSyncSettings(settings: SyncSettings)
    fun testWebdavConnection(url: String, username: String, appPassword: String): String
    fun syncNow(syncPassword: String): SyncResult
    fun readPromptSettings(): PromptSettings
    fun saveSkill(sharedSkill: String, skill: String)
    fun saveSystemPrompt(systemPrompt: String)
}

/** Production bridge backed by the UniFFI-generated `pulsemuse_core` bindings. */
class UniffiCoreBridge(private val dataDir: String) : CoreBridge {
    override fun coreVersion(): String = ffiCoreVersion()

    override fun configPath(): String = ffiConfigPath(dataDir)

    override fun loadConfigJson(): String = ffiLoadConfigJson(dataDir)

    override fun updateConfigJson(patchJson: String) = ffiUpdateConfigJson(dataDir, patchJson)

    override fun readTheme(): AppTheme = ffiReadTheme(dataDir)

    override fun setTheme(theme: AppTheme) = ffiSetTheme(dataDir, theme)

    override fun readDeviceSelection(): SavedDevice = ffiReadDeviceSelection(dataDir)

    override fun saveDeviceSelection(address: String?, name: String) =
        ffiSaveDeviceSelection(dataDir, address, name)

    override fun readSyncSettings(): SyncSettings = ffiReadSyncSettings(dataDir)

    override fun saveSyncSettings(settings: SyncSettings) = ffiSaveSyncSettings(dataDir, settings)

    override fun testWebdavConnection(url: String, username: String, appPassword: String): String =
        ffiTestWebdavConnection(url, username, appPassword)

    override fun syncNow(syncPassword: String): SyncResult = ffiSyncNow(dataDir, syncPassword)

    override fun readPromptSettings(): PromptSettings = ffiReadPromptSettings(dataDir)

    override fun saveSkill(sharedSkill: String, skill: String) =
        ffiSaveSkill(dataDir, sharedSkill, skill)

    override fun saveSystemPrompt(systemPrompt: String) =
        ffiSaveSystemPrompt(dataDir, systemPrompt)
}
