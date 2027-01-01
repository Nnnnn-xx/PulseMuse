package com.pulsemuse.android

import com.pulsemuse.android.core.AiBridge
import com.pulsemuse.android.core.CoreBridge
import com.pulsemuse.core.AppTheme
import com.pulsemuse.core.CoreException
import com.pulsemuse.core.DeviceSkillSetting
import com.pulsemuse.core.PromptSettings
import com.pulsemuse.core.SavedDevice
import com.pulsemuse.core.SyncItems
import com.pulsemuse.core.SyncResult
import com.pulsemuse.core.SyncSettings
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.CountDownLatch

data class ProviderSaveCall(
    val id: Long?,
    val name: String,
    val baseUrl: String,
    val apiKey: String,
    val models: List<String>,
)

data class SentMessage(
    val sessionId: Long,
    val text: String,
    val requestId: String,
)

data class AssistCall(
    val kind: String,
    val name: String,
    val content: String,
    val request: String,
)

class FakeCoreBridge(initialTheme: AppTheme = AppTheme.SYSTEM) : CoreBridge {
    var savedTheme: AppTheme = initialTheme
    var configJson: String = "{}"
    var failSave: Boolean = false
    val ai = FakeAiBridge()
    var savedDevice: SavedDevice = SavedDevice(null, "TF-ROCK", "tfrock")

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
        minVibrateLevel = 25,
        minVibrateSeconds = 30.0,
        heartbeatLevel = 25,
        activeDeviceKind = "tfrock",
        deviceSkills = listOf(
            DeviceSkillSetting(
                kind = "tfrock",
                name = "TF-ROCK",
                skill = "默认设备控制规则",
                defaultSkill = "默认设备控制规则",
                active = true,
            ),
        ),
    )
    var savedControlLimits: Triple<Long, Double, Long>? = null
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
    var lastSyncMode: String? = null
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

    override fun createAi(listener: (String) -> Unit): AiBridge {
        ai.bindListener(listener)
        return ai
    }

    override fun readDeviceSelection(): SavedDevice = savedDevice

    override fun saveDeviceSelection(address: String?, name: String, kind: String) {
        savedDevice = SavedDevice(address, name, kind)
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
        lastSyncMode = "sync"
        lastSyncPassword = syncPassword
        syncError?.let { throw it }
        return syncResult
    }

    override fun syncUpload(syncPassword: String): SyncResult {
        syncCalls++
        lastSyncMode = "upload"
        lastSyncPassword = syncPassword
        syncError?.let { throw it }
        return syncResult
    }

    override fun syncDownload(syncPassword: String): SyncResult {
        syncCalls++
        lastSyncMode = "download"
        lastSyncPassword = syncPassword
        syncError?.let { throw it }
        return syncResult
    }

    override fun readPromptSettings(): PromptSettings = promptSettings

    override fun saveControlLimits(minLevel: Long, minSeconds: Double, heartbeatLevel: Long) {
        savedControlLimits = Triple(minLevel, minSeconds, heartbeatLevel)
        promptSettings = promptSettings.copy(
            minVibrateLevel = minLevel,
            minVibrateSeconds = minSeconds,
            heartbeatLevel = heartbeatLevel,
        )
    }

    private fun canonicalKind(kind: String): String = when (kind.trim().lowercase()) {
        "tfrock", "tf-rock" -> "tfrock"
        else -> kind.trim().lowercase()
    }

    override fun saveSkill(sharedSkill: String, skill: String) {
        savedSkill = sharedSkill to skill
        val activeKind = canonicalKind(promptSettings.activeDeviceKind)
        promptSettings = promptSettings.copy(
            sharedSkill = sharedSkill.ifBlank { promptSettings.defaultSharedSkill },
            skill = if (activeKind == "tfrock") {
                skill.ifBlank { promptSettings.defaultSkill }
            } else {
                promptSettings.skill
            },
            deviceSkills = promptSettings.deviceSkills.map { device ->
                if (canonicalKind(device.kind) == activeKind) {
                    device.copy(skill = skill.ifBlank { device.defaultSkill })
                } else {
                    device
                }
            },
        )
    }

    override fun saveSharedSkill(sharedSkill: String) {
        savedSkill = sharedSkill to promptSettings.skill
        promptSettings = promptSettings.copy(
            sharedSkill = sharedSkill.ifBlank { promptSettings.defaultSharedSkill },
        )
    }

    override fun saveDeviceSkill(kind: String, skill: String) {
        val canonical = canonicalKind(kind)
        savedSkill = promptSettings.sharedSkill to skill
        promptSettings = promptSettings.copy(
            skill = if (canonical == canonicalKind(promptSettings.activeDeviceKind)) {
                skill.ifBlank { promptSettings.defaultSkill }
            } else {
                promptSettings.skill
            },
            deviceSkills = promptSettings.deviceSkills.map { device ->
                if (canonicalKind(device.kind) == canonical) {
                    device.copy(skill = skill.ifBlank { device.defaultSkill })
                } else {
                    device
                }
            },
        )
    }

    override fun resetSharedSkill() {
        savedSkill = "" to promptSettings.skill
        promptSettings = promptSettings.copy(sharedSkill = promptSettings.defaultSharedSkill)
    }

    override fun resetDeviceSkill(kind: String) {
        saveDeviceSkill(kind, "")
    }

    override fun saveSystemPrompt(systemPrompt: String) {
        savedSystemPrompt = systemPrompt
        promptSettings = promptSettings.copy(
            systemPrompt = systemPrompt.ifBlank { promptSettings.defaultSystemPrompt },
        )
    }
}

class FakeAiBridge : AiBridge {
    private var listener: ((String) -> Unit)? = null
    var stateText: String = defaultState()
    var messagesJson: String = """{"session_id":1,"messages":[]}"""
    var assistantReply: String = "你好，世界"
    var assistantHasControl: Boolean = false
    var fetchedModels: List<String> = listOf("model-a", "model-b")
    var failFetch: Boolean = false
    var failSaveProvider: Boolean = false
    var failSend: Boolean = false
    var failAssist: Boolean = false
    var assistReplyName: String = "AI 生成卡片"
    var assistReplyContent: String = "AI 生成内容"
    var onSend: ((Long, String, String) -> Unit)? = null
    var sendGate: CountDownLatch? = null
    var memoryUpdateCalls = mutableListOf<Pair<Long, String>>()
    var memoryUpdateSummary: String = """{"ok":true,"rounds":1,"inserted":0,"updated":0,"deleted":0}"""
    var onMemoryUpdate: ((Long) -> Unit)? = null
    private val memoryRows = mutableMapOf<String, JSONArray>()
    private val memoryInjectionModes = mutableMapOf<String, String>()
    private val memoryTableDefs: JSONArray by lazy { defaultMemoryTableDefs() }

    var nextProviderId = 1L
    var nextModelId = 1L
    var nextPersonaId = 2L
    var nextWorldbookId = 2L
    var nextUserCardId = 2L
    var nextSessionId = 1L
    private val sessionMessages = mutableMapOf<Long, String>()

    val savedProviders = mutableListOf<ProviderSaveCall>()
    val deletedProviders = mutableListOf<Long>()
    val removedModels = mutableListOf<Long>()
    val rolesJsonCalls = mutableListOf<String>()
    val fetchCalls = mutableListOf<Pair<String, String>>()
    val sentMessages = mutableListOf<SentMessage>()
    val assistCalls = mutableListOf<AssistCall>()

    fun bindListener(callback: (String) -> Unit) {
        listener = callback
    }

    fun emit(eventJson: String) {
        listener?.invoke(eventJson)
    }

    private fun defaultState(): String =
        """{"providers":[],"models":[],"roles":{"chat":{"model_id":null,"reasoning_effort":"low"},"memory":{"model_id":null,"reasoning_effort":"none"},"assist":{"model_id":null,"reasoning_effort":"low"}},"personas":[{"id":1,"name":"夏澄","content":"你是夏澄。","opening":"开场白"}],"worldbooks":[{"id":1,"name":"幻想世界","content":"魔法与冒险。"}],"user_cards":[{"id":1,"name":"我","content":"普通用户"}],"sessions":[],"auto_interval_layers":2,"auto_ref_layers":3,"context_budget":500000}"""

    private fun mutate(block: (JSONObject) -> Unit): String {
        val root = JSONObject(stateText)
        block(root)
        stateText = root.toString()
        return stateText
    }

    private fun clearRoleModel(root: JSONObject, removedModelIds: Set<Long>) {
        val roles = root.optJSONObject("roles") ?: return
        listOf("chat", "memory", "assist").forEach { key ->
            val role = roles.optJSONObject(key) ?: return@forEach
            if (!role.isNull("model_id") && role.optLong("model_id") in removedModelIds) {
                role.put("model_id", JSONObject.NULL)
            }
        }
    }

    override fun getStateJson(): String = stateText

    override fun saveProvider(
        id: Long?,
        name: String,
        baseUrl: String,
        apiKey: String,
        models: List<String>,
    ): String {
        if (failSaveProvider) throw CoreException.Ai("保存供应商失败")
        savedProviders += ProviderSaveCall(id, name, baseUrl, apiKey, models)
        return mutate { root ->
            val providers = root.optJSONArray("providers") ?: JSONArray()
            val modelArray = root.optJSONArray("models") ?: JSONArray()
            val providerId = id ?: nextProviderId++
            if (id == null) {
                providers.put(
                    JSONObject()
                        .put("id", providerId)
                        .put("name", name)
                        .put("base_url", baseUrl)
                        .put("api_key", apiKey),
                )
            } else {
                for (i in 0 until providers.length()) {
                    val provider = providers.getJSONObject(i)
                    if (provider.getLong("id") == providerId) {
                        provider.put("name", name)
                        provider.put("base_url", baseUrl)
                        provider.put("api_key", apiKey)
                    }
                }
            }
            for (i in 0 until modelArray.length()) {
                val model = modelArray.getJSONObject(i)
                if (model.getLong("provider_id") == providerId) {
                    model.put("provider_name", name)
                }
            }
            models.forEach { modelName ->
                val exists = (0 until modelArray.length()).any { i ->
                    val model = modelArray.getJSONObject(i)
                    model.getLong("provider_id") == providerId &&
                        model.getString("model") == modelName
                }
                if (!exists) {
                    modelArray.put(
                        JSONObject()
                            .put("id", nextModelId++)
                            .put("provider_id", providerId)
                            .put("model", modelName)
                            .put("provider_name", name),
                    )
                }
            }
            root.put("providers", providers)
            root.put("models", modelArray)
        }
    }

    override fun deleteProvider(id: Long): String {
        deletedProviders += id
        return mutate { root ->
            val providers = root.optJSONArray("providers") ?: JSONArray()
            val models = root.optJSONArray("models") ?: JSONArray()
            val removedModelIds = mutableSetOf<Long>()
            val keptModels = JSONArray()
            for (i in 0 until models.length()) {
                val model = models.getJSONObject(i)
                if (model.getLong("provider_id") == id) {
                    removedModelIds += model.getLong("id")
                } else {
                    keptModels.put(model)
                }
            }
            val keptProviders = JSONArray()
            for (i in 0 until providers.length()) {
                val provider = providers.getJSONObject(i)
                if (provider.getLong("id") != id) keptProviders.put(provider)
            }
            root.put("providers", keptProviders)
            root.put("models", keptModels)
            clearRoleModel(root, removedModelIds)
        }
    }

    override fun removeModel(id: Long): String {
        removedModels += id
        return mutate { root ->
            val models = root.optJSONArray("models") ?: JSONArray()
            val kept = JSONArray()
            for (i in 0 until models.length()) {
                val model = models.getJSONObject(i)
                if (model.getLong("id") != id) kept.put(model)
            }
            root.put("models", kept)
            clearRoleModel(root, setOf(id))
        }
    }

    override fun fetchModels(baseUrl: String, apiKey: String): List<String> {
        fetchCalls += baseUrl to apiKey
        if (failFetch) throw CoreException.Ai("获取模型列表失败")
        return fetchedModels
    }

    override fun setRolesJson(rolesJson: String): String {
        rolesJsonCalls += rolesJson
        val patch = JSONObject(rolesJson)
        return mutate { root ->
            val roles = root.optJSONObject("roles") ?: JSONObject()
            patch.keys().forEach { key ->
                roles.put(key, patch.getJSONObject(key))
            }
            root.put("roles", roles)
        }
    }

    override fun assistWrite(kind: String, name: String, content: String, request: String): String {
        assistCalls += AssistCall(kind, name, content, request)
        if (failAssist) throw CoreException.Ai("AI 辅助写卡失败")
        return JSONObject()
            .put("name", assistReplyName)
            .put("content", assistReplyContent)
            .toString()
    }

    override fun setReasoningEffort(effort: String): String = mutate { root ->
        root.put("reasoning_effort", effort)
        val roles = root.optJSONObject("roles") ?: JSONObject()
        val chat = roles.optJSONObject("chat") ?: JSONObject()
        chat.put("reasoning_effort", effort)
        roles.put("chat", chat)
        root.put("roles", roles)
    }

    override fun createPersona(name: String, content: String, opening: String): String {
        requireCardFields(name, content, "人设卡")
        return mutate { root ->
            val cards = root.optJSONArray("personas") ?: JSONArray()
            cards.put(
                JSONObject()
                    .put("id", nextPersonaId++)
                    .put("name", name.trim())
                    .put("content", content.trim())
                    .put("opening", opening.trim()),
            )
            root.put("personas", cards)
        }
    }

    override fun updatePersona(id: Long, name: String, content: String, opening: String): String {
        requireCardFields(name, content, "人设卡")
        return updateCard("personas", id, "人设卡") { card ->
            card.put("name", name.trim())
            card.put("content", content.trim())
            card.put("opening", opening.trim())
        }
    }

    override fun deletePersona(id: Long): String = deleteCard("personas", "persona_id", id, "人设卡")

    override fun createWorldbook(name: String, content: String): String {
        requireCardFields(name, content, "世界书")
        return mutate { root ->
            val cards = root.optJSONArray("worldbooks") ?: JSONArray()
            cards.put(
                JSONObject()
                    .put("id", nextWorldbookId++)
                    .put("name", name.trim())
                    .put("content", content.trim()),
            )
            root.put("worldbooks", cards)
        }
    }

    override fun updateWorldbook(id: Long, name: String, content: String): String {
        requireCardFields(name, content, "世界书")
        return updateCard("worldbooks", id, "世界书") { card ->
            card.put("name", name.trim())
            card.put("content", content.trim())
        }
    }

    override fun deleteWorldbook(id: Long): String = deleteCard("worldbooks", "worldbook_id", id, "世界书")

    override fun createUserCard(name: String, content: String): String {
        requireCardFields(name, content, "主角卡")
        return mutate { root ->
            val cards = root.optJSONArray("user_cards") ?: JSONArray()
            cards.put(
                JSONObject()
                    .put("id", nextUserCardId++)
                    .put("name", name.trim())
                    .put("content", content.trim()),
            )
            root.put("user_cards", cards)
        }
    }

    override fun updateUserCard(id: Long, name: String, content: String): String {
        requireCardFields(name, content, "主角卡")
        return updateCard("user_cards", id, "主角卡") { card ->
            card.put("name", name.trim())
            card.put("content", content.trim())
        }
    }

    override fun deleteUserCard(id: Long): String = deleteCard("user_cards", "user_card_id", id, "主角卡")

    private fun requireCardFields(name: String, content: String, label: String) {
        if (name.isBlank()) throw CoreException.Ai("${label}名称不能为空")
        if (content.isBlank()) throw CoreException.Ai("${label}内容不能为空")
    }

    private fun updateCard(
        arrayKey: String,
        id: Long,
        label: String,
        update: (JSONObject) -> Unit,
    ): String = mutate { root ->
        val cards = root.optJSONArray(arrayKey) ?: JSONArray()
        var found = false
        for (i in 0 until cards.length()) {
            val card = cards.getJSONObject(i)
            if (card.getLong("id") == id) {
                update(card)
                found = true
            }
        }
        if (!found) throw CoreException.Ai("${label}不存在")
        root.put(arrayKey, cards)
    }

    private fun deleteCard(arrayKey: String, refKey: String, id: Long, label: String): String =
        mutate { root ->
            val sessions = root.optJSONArray("sessions") ?: JSONArray()
            var refs = 0
            for (i in 0 until sessions.length()) {
                val session = sessions.getJSONObject(i)
                if (!session.isNull(refKey) && session.optLong(refKey) == id) refs++
            }
            if (refs > 0) throw CoreException.Ai("该${label}正被 ${refs} 个会话引用，无法删除")
            val cards = root.optJSONArray(arrayKey) ?: JSONArray()
            val kept = JSONArray()
            var found = false
            for (i in 0 until cards.length()) {
                val card = cards.getJSONObject(i)
                if (card.getLong("id") == id) {
                    found = true
                } else {
                    kept.put(card)
                }
            }
            if (!found) throw CoreException.Ai("${label}不存在")
            root.put(arrayKey, kept)
        }

    override fun createSession(
        name: String?,
        personaId: Long,
        worldbookId: Long?,
        userCardId: Long?,
    ): String {
        if (userCardId == null) throw CoreException.Ai("请选择有效的主角卡")
        val sessionId = nextSessionId++
        val updated = mutate { root ->
            val personas = root.optJSONArray("personas") ?: JSONArray()
            var personaName: String? = null
            var opening = ""
            for (i in 0 until personas.length()) {
                val persona = personas.getJSONObject(i)
                if (persona.getLong("id") == personaId) {
                    personaName = persona.optString("name")
                    opening = persona.optString("opening")
                }
            }
            if (personaName == null) throw CoreException.Ai("请选择有效的人设")
            val worldbooks = root.optJSONArray("worldbooks") ?: JSONArray()
            var worldbookName: String? = null
            if (worldbookId != null) {
                for (i in 0 until worldbooks.length()) {
                    val worldbook = worldbooks.getJSONObject(i)
                    if (worldbook.getLong("id") == worldbookId) {
                        worldbookName = worldbook.optString("name")
                    }
                }
                if (worldbookName == null) throw CoreException.Ai("所选世界书不存在")
            }
            val userCards = root.optJSONArray("user_cards") ?: JSONArray()
            var userCardName: String? = null
            for (i in 0 until userCards.length()) {
                val card = userCards.getJSONObject(i)
                if (card.getLong("id") == userCardId) {
                    userCardName = card.optString("name")
                }
            }
            if (userCardName == null) throw CoreException.Ai("所选主角卡不存在")
            val sessions = root.optJSONArray("sessions") ?: JSONArray()
            sessions.put(
                JSONObject()
                    .put("id", sessionId)
                    .put("name", name?.trim()?.ifEmpty { null } ?: "新会话")
                    .put("persona_id", personaId)
                    .put("worldbook_id", worldbookId ?: JSONObject.NULL)
                    .put("user_card_id", userCardId)
                    .put("persona_name", personaName)
                    .put("worldbook_name", worldbookName ?: JSONObject.NULL)
                    .put("user_card_name", userCardName),
            )
            root.put("sessions", sessions)
            val messages = JSONArray()
            if (opening.isNotBlank()) {
                messages.put(
                    JSONObject()
                        .put("id", 1)
                        .put("role", "assistant")
                        .put("content", opening)
                        .put("is_opening", true)
                        .put("has_control", false),
                )
            }
            val json = JSONObject()
                .put("session_id", sessionId)
                .put("messages", messages)
                .toString()
            messagesJson = json
            sessionMessages[sessionId] = json
        }
        return updated
    }

    override fun renameSession(id: Long, name: String): String {
        if (name.isBlank()) throw CoreException.Ai("会话名称不能为空")
        return mutate { root ->
            val sessions = root.optJSONArray("sessions") ?: JSONArray()
            var found = false
            for (i in 0 until sessions.length()) {
                val session = sessions.getJSONObject(i)
                if (session.getLong("id") == id) {
                    session.put("name", name.trim())
                    found = true
                }
            }
            if (!found) throw CoreException.Ai("会话不存在")
            root.put("sessions", sessions)
        }
    }

    override fun deleteSession(id: Long): String {
        sessionMessages.remove(id)
        return mutate { root ->
            val sessions = root.optJSONArray("sessions") ?: JSONArray()
            val kept = JSONArray()
            var found = false
            for (i in 0 until sessions.length()) {
                val session = sessions.getJSONObject(i)
                if (session.getLong("id") == id) {
                    found = true
                } else {
                    kept.put(session)
                }
            }
            if (!found) throw CoreException.Ai("会话不存在")
            root.put("sessions", kept)
        }
    }

    override fun messagesJson(sessionId: Long): String =
        sessionMessages[sessionId] ?: messagesJson

    override fun sendMessage(sessionId: Long, text: String, requestId: String): String {
        sentMessages += SentMessage(sessionId, text, requestId)
        if (failSend) throw CoreException.Ai("发送消息失败")
        val hook = onSend
        if (hook != null) {
            hook(sessionId, text, requestId)
        } else {
            emit(
                JSONObject()
                    .put("type", "delta")
                    .put("session_id", sessionId)
                    .put("request_id", requestId)
                    .put("content", assistantReply)
                    .toString(),
            )
        }
        sendGate?.await()
        emit(
            JSONObject()
                .put("type", "done")
                .put("session_id", sessionId)
                .put("request_id", requestId)
                .put("content", assistantReply)
                .put("cancelled", false)
                .put("message_id", 2)
                .toString(),
        )
        val root = JSONObject(messagesJson)
        val messages = root.optJSONArray("messages") ?: JSONArray()
        var nextId = 1L
        for (i in 0 until messages.length()) {
            nextId = maxOf(nextId, messages.getJSONObject(i).getLong("id") + 1)
        }
        messages.put(
            JSONObject()
                .put("id", nextId)
                .put("role", "user")
                .put("content", text)
                .put("is_opening", false)
                .put("has_control", false),
        )
        messages.put(
            JSONObject()
                .put("id", nextId + 1)
                .put("role", "assistant")
                .put("content", assistantReply)
                .put("is_opening", false)
                .put("has_control", assistantHasControl)
                .put(
                    "control",
                    if (assistantHasControl) {
                        JSONArray().put(
                            JSONObject()
                                .put("action", "vibrate")
                                .put("ok", true)
                                .put("level", 30),
                        )
                    } else {
                        JSONArray()
                    },
                ),
        )
        root.put("messages", messages)
        messagesJson = root.toString()
        sessionMessages[sessionId] = messagesJson
        return messagesJson
    }

    override fun regenerateLast(sessionId: Long, requestId: String): String {
        emit(
            JSONObject()
                .put("type", "done")
                .put("session_id", sessionId)
                .put("request_id", requestId)
                .put("content", assistantReply)
                .put("cancelled", false)
                .put("message_id", 2)
                .toString(),
        )
        return messagesJson
    }

    override fun stopGeneration(sessionId: Long): String = """{"ok":true}"""

    override fun setMemorySchedule(autoIntervalLayers: Long, autoRefLayers: Long): String {
        if (autoIntervalLayers < 1) throw CoreException.Ai("自动整理间隔层数必须为不小于 1 的整数")
        if (autoRefLayers < 1) throw CoreException.Ai("整理参考层数必须为不小于 1 的整数")
        return mutate { root ->
            root.put("auto_interval_layers", autoIntervalLayers)
            root.put("auto_ref_layers", autoRefLayers)
        }
    }

    override fun setContextBudget(budget: Long): String {
        if (budget <= 0) throw CoreException.Ai("上下文预算必须为正整数（tokens）")
        return mutate { root -> root.put("context_budget", budget) }
    }

    override fun memoryListTables(sessionId: Long): String {
        val tables = JSONArray()
        for (i in 0 until memoryTableDefs.length()) {
            tables.put(tableSummary(memoryTableDefs.getJSONObject(i), sessionId))
        }
        return JSONObject()
            .put("ok", true)
            .put("session_id", sessionId)
            .put("tables", tables)
            .toString()
    }

    override fun memoryDescribeTable(sessionId: Long, tableId: String): String {
        val def = tableDef(tableId)
        val mode = injectionMode(sessionId, def)
        return JSONObject()
            .put("ok", true)
            .put("session_id", sessionId)
            .put("id", def.getString("id"))
            .put("name", def.getString("name"))
            .put("single_row", def.optBoolean("single_row", false))
            .put("unique_key", "单行（row_id=1）")
            .put("injection_mode", mode)
            .put("injection_mode_label", injectionModeLabel(mode))
            .put("row_count", rowsFor(sessionId, tableId).length())
            .put("columns", def.getJSONArray("columns"))
            .put("rules", def.optString("rules", ""))
            .toString()
    }

    override fun memoryTableRows(sessionId: Long, tableId: String): String {
        val def = tableDef(tableId)
        val rows = rowsFor(sessionId, tableId)
        return JSONObject()
            .put("ok", true)
            .put("session_id", sessionId)
            .put("table", tableId)
            .put("table_name", def.getString("name"))
            .put("total_rows", rows.length())
            .put("rows", rows)
            .toString()
    }

    override fun memoryUpsertRows(sessionId: Long, tableId: String, rowsJson: String): String {
        val def = tableDef(tableId)
        val input = JSONArray(rowsJson)
        val rows = rowsFor(sessionId, tableId)
        val results = JSONArray()
        for (i in 0 until input.length()) {
            val patch = input.getJSONObject(i)
            var targetIndex = -1
            if (!patch.isNull("row_id")) {
                val rowId = patch.getLong("row_id")
                for (j in 0 until rows.length()) {
                    if (rows.getJSONObject(j).getLong("row_id") == rowId) {
                        targetIndex = j
                        break
                    }
                }
            }
            if (targetIndex >= 0) {
                val target = rows.getJSONObject(targetIndex)
                patch.keys().forEach { key ->
                    if (key != "row_id") target.put(key, patch.get(key))
                }
                target.put("updated_at", 0)
                results.put(JSONObject(target.toString()).put("action", "updated"))
            } else {
                if (def.optBoolean("single_row", false) && rows.length() > 0) {
                    throw CoreException.Ai("${def.getString("name")} 只允许单行，已存在 row_id=1")
                }
                val rowId = if (def.optBoolean("single_row", false)) 1L else nextRowId(rows)
                val created = JSONObject().put("row_id", rowId).put("updated_at", 0)
                patch.keys().forEach { key ->
                    if (key != "row_id") created.put(key, patch.get(key))
                }
                rows.put(created)
                results.put(JSONObject(created.toString()).put("action", "inserted"))
            }
        }
        return JSONObject()
            .put("ok", true)
            .put("session_id", sessionId)
            .put("table", tableId)
            .put("table_name", def.getString("name"))
            .put("upserted", results.length())
            .put("rows", results)
            .toString()
    }

    override fun memoryInsertRows(sessionId: Long, tableId: String, rowsJson: String): String {
        val def = tableDef(tableId)
        val input = JSONArray(rowsJson)
        val rows = rowsFor(sessionId, tableId)
        val results = JSONArray()
        for (i in 0 until input.length()) {
            if (def.optBoolean("single_row", false) && rows.length() > 0) {
                throw CoreException.Ai("${def.getString("name")} 只允许单行，已存在 row_id=1")
            }
            val patch = input.getJSONObject(i)
            val rowId = if (def.optBoolean("single_row", false)) 1L else nextRowId(rows)
            val created = JSONObject().put("row_id", rowId).put("updated_at", 0)
            patch.keys().forEach { key ->
                if (key != "row_id") created.put(key, patch.get(key))
            }
            rows.put(created)
            results.put(JSONObject(created.toString()).put("action", "inserted"))
        }
        return JSONObject()
            .put("ok", true)
            .put("session_id", sessionId)
            .put("table", tableId)
            .put("table_name", def.getString("name"))
            .put("upserted", results.length())
            .put("rows", results)
            .toString()
    }

    override fun memoryDeleteRows(sessionId: Long, tableId: String, rowIds: List<Long>): String {
        val def = tableDef(tableId)
        val rows = rowsFor(sessionId, tableId)
        val deleted = JSONArray()
        val notFound = JSONArray()
        rowIds.forEach { rowId ->
            var removed = false
            for (i in rows.length() - 1 downTo 0) {
                if (rows.getJSONObject(i).getLong("row_id") == rowId) {
                    rows.remove(i)
                    removed = true
                    break
                }
            }
            if (removed) deleted.put(rowId) else notFound.put(rowId)
        }
        return JSONObject()
            .put("ok", true)
            .put("session_id", sessionId)
            .put("table", tableId)
            .put("table_name", def.getString("name"))
            .put("deleted", deleted)
            .put("not_found", notFound)
            .toString()
    }

    override fun memorySetInjectionMode(sessionId: Long, tableId: String, mode: String): String {
        val def = tableDef(tableId)
        if (mode !in listOf("full", "index_keyword", "tool_only")) {
            throw CoreException.Ai("未知注入方式")
        }
        memoryInjectionModes["$sessionId:$tableId"] = mode
        return JSONObject()
            .put("ok", true)
            .put("session_id", sessionId)
            .put("table", tableId)
            .put("table_name", def.getString("name"))
            .put("injection_mode", mode)
            .put("injection_mode_label", injectionModeLabel(mode))
            .toString()
    }

    var memoryScheduleOverride: String? = null

    override fun memoryScheduleState(sessionId: Long): String {
        memoryScheduleOverride?.let { return it }
        val root = JSONObject(stateText)
        val messages = JSONObject(messagesJson).optJSONArray("messages") ?: JSONArray()
        var total = 0
        for (i in 0 until messages.length()) {
            if (!messages.getJSONObject(i).optBoolean("is_opening", false)) total++
        }
        return JSONObject()
            .put("session_id", sessionId)
            .put("state", "idle")
            .put("pending", false)
            .put("processed_layers", total)
            .put("total_layers", total)
            .put("unprocessed_layers", 0)
            .put("auto_interval_layers", root.optInt("auto_interval_layers", 2))
            .put("auto_ref_layers", root.optInt("auto_ref_layers", 3))
            .put("last_error", JSONObject.NULL)
            .toString()
    }

    override fun updateMemoryNow(sessionId: Long, requestId: String): String {
        memoryUpdateCalls += sessionId to requestId
        onMemoryUpdate?.invoke(sessionId)
        return memoryUpdateSummary
    }

    override fun skipPendingMemoryUpdate(sessionId: Long): String = memoryScheduleState(sessionId)

    override fun retryMemoryUpdate(sessionId: Long, requestId: String): String {
        memoryUpdateCalls += sessionId to requestId
        onMemoryUpdate?.invoke(sessionId)
        return memoryUpdateSummary
    }

    private fun tableDef(tableId: String): JSONObject {
        for (i in 0 until memoryTableDefs.length()) {
            val def = memoryTableDefs.getJSONObject(i)
            if (def.getString("id") == tableId) return def
        }
        throw CoreException.Ai("未知记忆表：$tableId")
    }

    private fun rowsFor(sessionId: Long, tableId: String): JSONArray =
        memoryRows.getOrPut("$sessionId:$tableId") { JSONArray() }

    private fun nextRowId(rows: JSONArray): Long {
        var max = 0L
        for (i in 0 until rows.length()) {
            max = maxOf(max, rows.getJSONObject(i).getLong("row_id"))
        }
        return max + 1
    }

    private fun injectionMode(sessionId: Long, def: JSONObject): String =
        memoryInjectionModes["$sessionId:${def.getString("id")}"]
            ?: def.optString("default_injection", "full")

    private fun injectionModeLabel(mode: String): String = when (mode) {
        "index_keyword" -> "索引关键词"
        "tool_only" -> "仅工具"
        else -> "完整注入"
    }

    private fun tableSummary(def: JSONObject, sessionId: Long): JSONObject {
        val mode = injectionMode(sessionId, def)
        return JSONObject()
            .put("id", def.getString("id"))
            .put("name", def.getString("name"))
            .put("single_row", def.optBoolean("single_row", false))
            .put("injection_mode", mode)
            .put("injection_mode_label", injectionModeLabel(mode))
            .put("row_count", rowsFor(sessionId, def.getString("id")).length())
            .put("columns", def.getJSONArray("columns"))
    }
}

private fun memCol(
    name: String,
    type: String = "text",
    required: Boolean = false,
    maxLen: Int? = null,
    default: String = "",
    format: String? = null,
    enum: List<String> = emptyList(),
    min: Long? = null,
    max: Long? = null,
): JSONObject = JSONObject()
    .put("name", name)
    .put("type", type)
    .put("required", required)
    .put("max_len", maxLen ?: JSONObject.NULL)
    .put("default", default)
    .put("format", format ?: JSONObject.NULL)
    .put("enum", JSONArray(enum))
    .put("min", min ?: JSONObject.NULL)
    .put("max", max ?: JSONObject.NULL)

private fun memTable(
    id: String,
    name: String,
    singleRow: Boolean,
    columns: List<JSONObject>,
    rules: String = "",
): JSONObject = JSONObject()
    .put("id", id)
    .put("name", name)
    .put("single_row", singleRow)
    .put("default_injection", if (singleRow) "full" else "index_keyword")
    .put("columns", JSONArray(columns))
    .put("rules", rules)

private fun defaultMemoryTableDefs(): JSONArray = JSONArray()
    .put(
        memTable(
            "global_data", "全局数据表", true,
            listOf(
                memCol("当前详细地点", "str", true, 100),
                memCol("上轮场景时间", "str", false, 30, format = "YYYY-MM-DD HH:MM 周几"),
                memCol("经过的时间", "str", true, 40),
                memCol("当前时间", "str", true, 30, format = "YYYY-MM-DD HH:MM 周几"),
            ),
        ),
    )
    .put(
        memTable(
            "protagonist_info", "主角信息表", true,
            listOf(
                memCol("姓名", "str", true, 50),
                memCol("性别", "str", true, 20),
                memCol("生日", "str", false, 10),
                memCol("外貌特征", "text", true, 60),
                memCol("身份背景", "text", true, 100),
                memCol("近况", "text", false, 200, default = "一切如常"),
            ),
        ),
    )
    .put(
        memTable(
            "romance_targets", "恋爱对象表", false,
            listOf(
                memCol("姓名", "str", true, 50),
                memCol("性别", "str", false, 20),
                memCol("生日", "str", false, 10),
                memCol("一句话介绍", "text", false, 30),
                memCol("外貌特征", "text", false, 200),
                memCol("身份", "text", false, 40),
                memCol("语言风格和口癖", "text", false, 300),
                memCol("对主角态度", "text", false, 80),
                memCol("过往经历", "text", false, 1000),
                memCol("最近亲密互动", "text", false, 50),
            ),
        ),
    )
    .put(
        memTable(
            "important_characters", "重要角色表", false,
            listOf(
                memCol("姓名", "str", true, 50),
                memCol("性别", "str", true, 20),
                memCol("生日", "str", false, 10),
                memCol("一句话介绍", "text", true, 30),
                memCol("外貌特征", "text", true, 200),
                memCol("身份", "text", true, 40),
                memCol("语言风格和口癖", "text", false, 300),
                memCol("对主角态度", "text", false, 80),
                memCol("过往经历", "text", true, 1000),
            ),
        ),
    )
    .put(
        memTable(
            "character_relations", "人物关系表", false,
            listOf(
                memCol("人物A", "str", true, 50),
                memCol("人物B", "str", true, 50),
                memCol("关系类型", "text", true, 20),
                memCol("相互看法", "text", false, 60),
                memCol("起因备注", "text", false, 60),
                memCol("关系状态", "text", false, 60),
            ),
        ),
    )
    .put(
        memTable(
            "present_characters", "在场角色表", false,
            listOf(
                memCol("姓名", "str", true, 50),
                memCol("当前状态", "text", true, 300),
                memCol("内心想法", "text", true, 100),
                memCol("下一步打算", "text", true, 100),
                memCol("当前穿搭", "text", true, 100),
                memCol("上装", "text", true, 300),
                memCol("下装", "text", true, 300),
                memCol("内衣/内裤", "text", true, 300),
                memCol("袜子", "text", true, 300),
                memCol("鞋子", "text", true, 300),
                memCol("饰品", "text", true, 300),
                memCol("情绪", "str", true, 10),
            ),
        ),
    )
    .put(
        memTable(
            "instant_physiology", "即时生理反应表", false,
            listOf(
                memCol("姓名", "str", true, 50),
                memCol("胸部", "text", true, 30),
                memCol("下体", "text", true, 30),
                memCol("口穴", "text", true, 20, default = "未变化"),
                memCol("菊穴", "text", true, 20, default = "未变化"),
                memCol("其他部位", "text", true, 30, default = "正常"),
            ),
        ),
    )
    .put(
        memTable(
            "nsfw_info", "NSFW信息表", false,
            listOf(
                memCol("姓名", "str", true, 50),
                memCol("身高/体重", "text", true, 40),
                memCol("三围/罩杯", "text", true, 40),
                memCol("身材与特异性征", "text", true, 100),
                memCol("性爱接受度和XP倾向", "text", true, 90),
                memCol("性经验程度", "text", true, 100),
                memCol("下体状态", "text", true, 90),
                memCol("后庭状态", "text", true, 70),
                memCol("泌乳/体液状态", "text", true, 70),
                memCol("床上淫语风格", "text", true, 80),
                memCol("羞耻点/心理防线", "text", true, 100),
                memCol("调教值", "int", false, min = 0, max = 1000),
                memCol("性爱次数", "int", false, min = 0),
                memCol("最近性行为", "text", false, 100),
                memCol("对主角的称呼", "text", false, 30),
            ),
        ),
    )
    .put(
        memTable(
            "chronicle", "纪要表", false,
            listOf(
                memCol("编码索引", "str", true, 10),
                memCol("时间跨度", "str", false, 40),
                memCol("概览", "text", false, 40),
                memCol("纪要", "text", false, 600),
                memCol("重要对话", "text", false, 500),
            ),
        ),
    )
