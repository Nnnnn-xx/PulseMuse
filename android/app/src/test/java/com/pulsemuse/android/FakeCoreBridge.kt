package com.pulsemuse.android

import com.pulsemuse.android.core.AiBridge
import com.pulsemuse.android.core.CoreBridge
import com.pulsemuse.core.AppTheme
import com.pulsemuse.core.CoreException
import com.pulsemuse.core.SavedDevice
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

    fun bindListener(callback: (String) -> Unit) {
        listener = callback
    }

    fun emit(eventJson: String) {
        listener?.invoke(eventJson)
    }

    private fun defaultState(): String =
        """{"providers":[],"models":[],"roles":{"chat":{"model_id":null,"reasoning_effort":"low"},"memory":{"model_id":null,"reasoning_effort":"none"},"assist":{"model_id":null,"reasoning_effort":"low"}},"personas":[{"id":1,"name":"夏澄","content":"你是夏澄。","opening":"开场白"}],"worldbooks":[{"id":1,"name":"幻想世界","content":"魔法与冒险。"}],"user_cards":[{"id":1,"name":"我","content":"普通用户"}],"sessions":[]}"""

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
                .put("has_control", false),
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
}
