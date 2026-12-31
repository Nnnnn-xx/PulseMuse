package com.pulsemuse.android.core

import com.pulsemuse.core.AiCore
import com.pulsemuse.core.AiEventListener
import com.pulsemuse.core.AndroidControl
import com.pulsemuse.core.AppTheme
import com.pulsemuse.core.PromptSettings
import com.pulsemuse.core.SavedDevice
import com.pulsemuse.core.SyncResult
import com.pulsemuse.core.SyncSettings
import com.pulsemuse.core.configPath as ffiConfigPath
import com.pulsemuse.core.coreVersion as ffiCoreVersion
import com.pulsemuse.core.fetchModels as ffiFetchModels
import com.pulsemuse.core.loadConfigJson as ffiLoadConfigJson
import com.pulsemuse.core.readDeviceSelection as ffiReadDeviceSelection
import com.pulsemuse.core.readPromptSettings as ffiReadPromptSettings
import com.pulsemuse.core.readSyncSettings as ffiReadSyncSettings
import com.pulsemuse.core.readTheme as ffiReadTheme
import com.pulsemuse.core.saveDeviceSelection as ffiSaveDeviceSelection
import com.pulsemuse.core.resetDeviceSkill as ffiResetDeviceSkill
import com.pulsemuse.core.resetSharedSkill as ffiResetSharedSkill
import com.pulsemuse.core.saveControlLimits as ffiSaveControlLimits
import com.pulsemuse.core.saveDeviceSkill as ffiSaveDeviceSkill
import com.pulsemuse.core.saveSharedSkill as ffiSaveSharedSkill
import com.pulsemuse.core.saveSkill as ffiSaveSkill
import com.pulsemuse.core.saveSyncSettings as ffiSaveSyncSettings
import com.pulsemuse.core.saveSystemPrompt as ffiSaveSystemPrompt
import com.pulsemuse.core.setTheme as ffiSetTheme
import com.pulsemuse.core.syncDownload as ffiSyncDownload
import com.pulsemuse.core.syncNow as ffiSyncNow
import com.pulsemuse.core.syncUpload as ffiSyncUpload
import com.pulsemuse.core.testWebdavConnection as ffiTestWebdavConnection
import com.pulsemuse.core.updateConfigJson as ffiUpdateConfigJson

/** Kotlin seam over the Rust AI core; tests substitute a fake implementation. */
interface AiBridge {
    fun getStateJson(): String
    fun saveProvider(
        id: Long?,
        name: String,
        baseUrl: String,
        apiKey: String,
        models: List<String>,
    ): String
    fun deleteProvider(id: Long): String
    fun removeModel(id: Long): String
    fun fetchModels(baseUrl: String, apiKey: String): List<String>
    fun setRolesJson(rolesJson: String): String
    fun setReasoningEffort(effort: String): String
    fun assistWrite(kind: String, name: String, content: String, request: String): String
    fun createPersona(name: String, content: String, opening: String): String
    fun updatePersona(id: Long, name: String, content: String, opening: String): String
    fun deletePersona(id: Long): String
    fun createWorldbook(name: String, content: String): String
    fun updateWorldbook(id: Long, name: String, content: String): String
    fun deleteWorldbook(id: Long): String
    fun createUserCard(name: String, content: String): String
    fun updateUserCard(id: Long, name: String, content: String): String
    fun deleteUserCard(id: Long): String
    fun createSession(
        name: String?,
        personaId: Long,
        worldbookId: Long?,
        userCardId: Long?,
    ): String
    fun renameSession(id: Long, name: String): String
    fun deleteSession(id: Long): String
    fun messagesJson(sessionId: Long): String
    fun sendMessage(sessionId: Long, text: String, requestId: String): String
    fun regenerateLast(sessionId: Long, requestId: String): String
    fun stopGeneration(sessionId: Long): String
    fun setMemorySchedule(autoIntervalLayers: Long, autoRefLayers: Long): String
    fun setContextBudget(budget: Long): String
    fun memoryListTables(sessionId: Long): String
    fun memoryDescribeTable(sessionId: Long, tableId: String): String
    fun memoryTableRows(sessionId: Long, tableId: String): String
    fun memoryUpsertRows(sessionId: Long, tableId: String, rowsJson: String): String
    fun memoryInsertRows(sessionId: Long, tableId: String, rowsJson: String): String
    fun memoryDeleteRows(sessionId: Long, tableId: String, rowIds: List<Long>): String
    fun memorySetInjectionMode(sessionId: Long, tableId: String, mode: String): String
    fun memoryScheduleState(sessionId: Long): String
    fun updateMemoryNow(sessionId: Long, requestId: String): String
    fun skipPendingMemoryUpdate(sessionId: Long): String
    fun retryMemoryUpdate(sessionId: Long, requestId: String): String
}

/** Kotlin seam over the Rust core; tests substitute a fake implementation. */
interface CoreBridge {
    fun coreVersion(): String
    fun configPath(): String
    fun loadConfigJson(): String
    fun updateConfigJson(patchJson: String)
    fun readTheme(): AppTheme
    fun setTheme(theme: AppTheme)
    fun createAi(listener: (String) -> Unit): AiBridge
    fun readDeviceSelection(): SavedDevice
    fun saveDeviceSelection(address: String?, name: String, kind: String)
    fun readSyncSettings(): SyncSettings
    fun saveSyncSettings(settings: SyncSettings)
    fun testWebdavConnection(url: String, username: String, appPassword: String): String
    fun syncNow(syncPassword: String): SyncResult
    fun syncUpload(syncPassword: String): SyncResult
    fun syncDownload(syncPassword: String): SyncResult
    fun readPromptSettings(): PromptSettings
    fun saveSkill(sharedSkill: String, skill: String)
    fun saveSharedSkill(sharedSkill: String)
    fun saveDeviceSkill(kind: String, skill: String)
    fun resetSharedSkill()
    fun resetDeviceSkill(kind: String)
    fun saveControlLimits(minLevel: Long, minSeconds: Double, heartbeatLevel: Long)
    fun saveSystemPrompt(systemPrompt: String)
}

/** Production bridge backed by the UniFFI-generated `pulsemuse_core` bindings. */
class UniffiCoreBridge(private val dataDir: String) : CoreBridge {
    private var control: AndroidControl? = null

    /** Attach the shared Android device control so built-in AI tools drive the same connection. */
    fun attachControl(control: AndroidControl) {
        this.control = control
    }
    override fun coreVersion(): String = ffiCoreVersion()

    override fun configPath(): String = ffiConfigPath(dataDir)

    override fun loadConfigJson(): String = ffiLoadConfigJson(dataDir)

    override fun updateConfigJson(patchJson: String) = ffiUpdateConfigJson(dataDir, patchJson)

    override fun readTheme(): AppTheme = ffiReadTheme(dataDir)

    override fun setTheme(theme: AppTheme) = ffiSetTheme(dataDir, theme)

    override fun createAi(listener: (String) -> Unit): AiBridge {
        val eventListener = object : AiEventListener {
            override fun onEvent(eventJson: String) {
                listener(eventJson)
            }
        }
        val core = control?.let { AiCore.newWithControl(dataDir, eventListener, it) }
            ?: AiCore(dataDir, eventListener)
        return UniffiAiBridge(core)
    }

    override fun readDeviceSelection(): SavedDevice = ffiReadDeviceSelection(dataDir)

    override fun saveDeviceSelection(address: String?, name: String, kind: String) =
        ffiSaveDeviceSelection(dataDir, address, name, kind)

    override fun readSyncSettings(): SyncSettings = ffiReadSyncSettings(dataDir)

    override fun saveSyncSettings(settings: SyncSettings) = ffiSaveSyncSettings(dataDir, settings)

    override fun testWebdavConnection(url: String, username: String, appPassword: String): String =
        ffiTestWebdavConnection(url, username, appPassword)

    override fun syncNow(syncPassword: String): SyncResult = ffiSyncNow(dataDir, syncPassword)

    override fun syncUpload(syncPassword: String): SyncResult = ffiSyncUpload(dataDir, syncPassword)

    override fun syncDownload(syncPassword: String): SyncResult = ffiSyncDownload(dataDir, syncPassword)

    override fun readPromptSettings(): PromptSettings = ffiReadPromptSettings(dataDir)

    override fun saveSkill(sharedSkill: String, skill: String) =
        ffiSaveSkill(dataDir, sharedSkill, skill)

    override fun saveSharedSkill(sharedSkill: String) =
        ffiSaveSharedSkill(dataDir, sharedSkill)

    override fun saveDeviceSkill(kind: String, skill: String) =
        ffiSaveDeviceSkill(dataDir, kind, skill)

    override fun resetSharedSkill() = ffiResetSharedSkill(dataDir)

    override fun resetDeviceSkill(kind: String) = ffiResetDeviceSkill(dataDir, kind)

    override fun saveControlLimits(minLevel: Long, minSeconds: Double, heartbeatLevel: Long) =
        ffiSaveControlLimits(dataDir, minLevel, minSeconds, heartbeatLevel)

    override fun saveSystemPrompt(systemPrompt: String) =
        ffiSaveSystemPrompt(dataDir, systemPrompt)
}

private class UniffiAiBridge(private val core: AiCore) : AiBridge {
    override fun getStateJson(): String = core.getStateJson()

    override fun saveProvider(
        id: Long?,
        name: String,
        baseUrl: String,
        apiKey: String,
        models: List<String>,
    ): String = core.saveProvider(id, name, baseUrl, apiKey, models)

    override fun deleteProvider(id: Long): String = core.deleteProvider(id)

    override fun removeModel(id: Long): String = core.removeModel(id)

    override fun fetchModels(baseUrl: String, apiKey: String): List<String> =
        ffiFetchModels(baseUrl, apiKey)

    override fun setRolesJson(rolesJson: String): String = core.setRolesJson(rolesJson)

    override fun setReasoningEffort(effort: String): String = core.setReasoningEffort(effort)
    override fun assistWrite(kind: String, name: String, content: String, request: String): String =
        core.assistWrite(kind, name, content, request)
    override fun createPersona(name: String, content: String, opening: String): String =
        core.createPersona(name, content, opening)

    override fun updatePersona(id: Long, name: String, content: String, opening: String): String =
        core.updatePersona(id, name, content, opening)

    override fun deletePersona(id: Long): String = core.deletePersona(id)

    override fun createWorldbook(name: String, content: String): String =
        core.createWorldbook(name, content)

    override fun updateWorldbook(id: Long, name: String, content: String): String =
        core.updateWorldbook(id, name, content)

    override fun deleteWorldbook(id: Long): String = core.deleteWorldbook(id)

    override fun createUserCard(name: String, content: String): String =
        core.createUserCard(name, content)

    override fun updateUserCard(id: Long, name: String, content: String): String =
        core.updateUserCard(id, name, content)

    override fun deleteUserCard(id: Long): String = core.deleteUserCard(id)

    override fun createSession(
        name: String?,
        personaId: Long,
        worldbookId: Long?,
        userCardId: Long?,
    ): String = core.createSession(name, personaId, worldbookId, userCardId)

    override fun renameSession(id: Long, name: String): String = core.renameSession(id, name)

    override fun deleteSession(id: Long): String = core.deleteSession(id)

    override fun messagesJson(sessionId: Long): String = core.messagesJson(sessionId)

    override fun sendMessage(sessionId: Long, text: String, requestId: String): String =
        core.sendMessage(sessionId, text, requestId)

    override fun regenerateLast(sessionId: Long, requestId: String): String =
        core.regenerateLast(sessionId, requestId)

    override fun stopGeneration(sessionId: Long): String = core.stopGeneration(sessionId)

    override fun setMemorySchedule(autoIntervalLayers: Long, autoRefLayers: Long): String =
        core.setMemorySchedule(autoIntervalLayers, autoRefLayers)

    override fun setContextBudget(budget: Long): String = core.setContextBudget(budget)

    override fun memoryListTables(sessionId: Long): String = core.memoryListTables(sessionId)

    override fun memoryDescribeTable(sessionId: Long, tableId: String): String =
        core.memoryDescribeTable(sessionId, tableId)

    override fun memoryTableRows(sessionId: Long, tableId: String): String =
        core.memoryTableRows(sessionId, tableId)

    override fun memoryUpsertRows(sessionId: Long, tableId: String, rowsJson: String): String =
        core.memoryUpsertRows(sessionId, tableId, rowsJson)

    override fun memoryInsertRows(sessionId: Long, tableId: String, rowsJson: String): String =
        core.memoryInsertRows(sessionId, tableId, rowsJson)

    override fun memoryDeleteRows(sessionId: Long, tableId: String, rowIds: List<Long>): String =
        core.memoryDeleteRows(sessionId, tableId, rowIds)

    override fun memorySetInjectionMode(sessionId: Long, tableId: String, mode: String): String =
        core.memorySetInjectionMode(sessionId, tableId, mode)

    override fun memoryScheduleState(sessionId: Long): String =
        core.memoryScheduleState(sessionId)

    override fun updateMemoryNow(sessionId: Long, requestId: String): String =
        core.updateMemoryNow(sessionId, requestId)

    override fun skipPendingMemoryUpdate(sessionId: Long): String =
        core.skipPendingMemoryUpdate(sessionId)

    override fun retryMemoryUpdate(sessionId: Long, requestId: String): String =
        core.retryMemoryUpdate(sessionId, requestId)
}
