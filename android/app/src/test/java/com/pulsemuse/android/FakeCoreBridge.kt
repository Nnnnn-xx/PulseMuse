package com.pulsemuse.android

import com.pulsemuse.android.core.AiBridge
import com.pulsemuse.android.core.CoreBridge
import com.pulsemuse.core.AppTheme
import com.pulsemuse.core.CoreException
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

class FakeCoreBridge(initialTheme: AppTheme = AppTheme.SYSTEM) : CoreBridge {
    var savedTheme: AppTheme = initialTheme
    var configJson: String = "{}"
    var failSave: Boolean = false
    val ai = FakeAiBridge()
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

    override fun createAi(listener: (String) -> Unit): AiBridge {
        ai.bindListener(listener)
        return ai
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

class FakeAiBridge : AiBridge {
    private var listener: ((String) -> Unit)? = null
    var stateText: String = defaultState()
    var messagesJson: String = """{"session_id":1,"messages":[]}"""
    var assistantReply: String = "你好，世界"
    var fetchedModels: List<String> = listOf("model-a", "model-b")
    var failFetch: Boolean = false
    var failSaveProvider: Boolean = false
    var failSend: Boolean = false
    var onSend: ((Long, String, String) -> Unit)? = null
    var sendGate: CountDownLatch? = null

    var nextProviderId = 1L
    var nextModelId = 1L
    var nextUserCardId = 1L
    var nextSessionId = 1L

    val savedProviders = mutableListOf<ProviderSaveCall>()
    val deletedProviders = mutableListOf<Long>()
    val removedModels = mutableListOf<Long>()
    val rolesJsonCalls = mutableListOf<String>()
    val fetchCalls = mutableListOf<Pair<String, String>>()
    val sentMessages = mutableListOf<SentMessage>()

    fun bindListener(callback: (String) -> Unit) {
        listener = callback
    }

    fun emit(eventJson: String) {
        listener?.invoke(eventJson)
    }

    private fun defaultState(): String =
        """{"providers":[],"models":[],"roles":{"chat":{"model_id":null,"reasoning_effort":"low"},"memory":{"model_id":null,"reasoning_effort":"none"},"assist":{"model_id":null,"reasoning_effort":"low"}},"personas":[{"id":1,"name":"夏澄","content":"你是夏澄。","opening":"开场白"}],"user_cards":[],"sessions":[]}"""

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

    override fun setReasoningEffort(effort: String): String = mutate { root ->
        root.put("reasoning_effort", effort)
        val roles = root.optJSONObject("roles") ?: JSONObject()
        val chat = roles.optJSONObject("chat") ?: JSONObject()
        chat.put("reasoning_effort", effort)
        roles.put("chat", chat)
        root.put("roles", roles)
    }

    override fun createUserCard(name: String, content: String): String = mutate { root ->
        val cards = root.optJSONArray("user_cards") ?: JSONArray()
        cards.put(
            JSONObject()
                .put("id", nextUserCardId++)
                .put("name", name)
                .put("content", content),
        )
        root.put("user_cards", cards)
    }

    override fun createSession(
        name: String?,
        personaId: Long,
        worldbookId: Long?,
        userCardId: Long?,
    ): String {
        val sessionId = nextSessionId++
        val updated = mutate { root ->
            val sessions = root.optJSONArray("sessions") ?: JSONArray()
            sessions.put(
                JSONObject()
                    .put("id", sessionId)
                    .put("name", name ?: "新会话")
                    .put("persona_id", personaId)
                    .put("worldbook_id", worldbookId ?: JSONObject.NULL)
                    .put("user_card_id", userCardId ?: JSONObject.NULL),
            )
            root.put("sessions", sessions)
        }
        val root = JSONObject(updated)
        val personas = root.optJSONArray("personas") ?: JSONArray()
        var opening = ""
        for (i in 0 until personas.length()) {
            val persona = personas.getJSONObject(i)
            if (persona.getLong("id") == personaId) {
                opening = persona.optString("opening")
            }
        }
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
        messagesJson = JSONObject()
            .put("session_id", sessionId)
            .put("messages", messages)
            .toString()
        return updated
    }

    override fun messagesJson(sessionId: Long): String = messagesJson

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
                .put("has_control", false),
        )
        root.put("messages", messages)
        messagesJson = root.toString()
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
}
