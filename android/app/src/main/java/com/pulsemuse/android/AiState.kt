package com.pulsemuse.android

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.pulsemuse.android.core.AiBridge
import com.pulsemuse.android.core.CoreBridge
import com.pulsemuse.core.CoreException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

data class ProviderConfig(
    val id: Long,
    val name: String,
    val baseUrl: String,
    val apiKey: String,
)

data class ModelConfigEntry(
    val id: Long,
    val providerId: Long,
    val model: String,
    val providerName: String,
)

data class RoleConfig(
    val modelId: Long?,
    val reasoningEffort: String,
)

data class RoleAssignments(
    val chat: RoleConfig,
    val memory: RoleConfig,
    val assist: RoleConfig,
) {
    fun role(key: String): RoleConfig = when (key) {
        "chat" -> chat
        "memory" -> memory
        else -> assist
    }
}

data class PersonaSummary(
    val id: Long,
    val name: String,
    val content: String,
    val opening: String,
)

data class UserCardSummary(
    val id: Long,
    val name: String,
    val content: String,
)

data class WorldbookSummary(
    val id: Long,
    val name: String,
    val content: String,
)

data class SessionSummary(
    val id: Long,
    val name: String,
    val personaId: Long,
    val worldbookId: Long?,
    val userCardId: Long?,
    val personaName: String,
    val worldbookName: String?,
    val userCardName: String?,
)

data class AiSnapshot(
    val providers: List<ProviderConfig> = emptyList(),
    val models: List<ModelConfigEntry> = emptyList(),
    val roles: RoleAssignments = RoleAssignments(
        chat = RoleConfig(null, "low"),
        memory = RoleConfig(null, "none"),
        assist = RoleConfig(null, "low"),
    ),
    val personas: List<PersonaSummary> = emptyList(),
    val worldbooks: List<WorldbookSummary> = emptyList(),
    val userCards: List<UserCardSummary> = emptyList(),
    val sessions: List<SessionSummary> = emptyList(),
    val autoIntervalLayers: Int = 2,
    val autoRefLayers: Int = 3,
    val contextBudget: Long = 500000,
)

data class AiControlStep(
    val strength: Double,
    val seconds: Double,
)

data class AiControlRecord(
    val action: String,
    val ok: Boolean = true,
    val level: Int? = null,
    val seconds: Double? = null,
    val loop: Boolean = false,
    val steps: List<AiControlStep> = emptyList(),
    val error: String? = null,
)

data class ChatMessage(
    val id: Long,
    val role: String,
    val content: String,
    val isOpening: Boolean,
    val hasControl: Boolean,
    val controls: List<AiControlRecord> = emptyList(),
)

data class MemoryColumn(
    val name: String,
    val type: String,
    val required: Boolean,
    val maxLen: Int?,
    val defaultValue: String,
    val format: String?,
    val enumValues: List<String>,
    val min: Long?,
    val max: Long?,
)

data class MemoryTableSummary(
    val id: String,
    val name: String,
    val rowCount: Int,
    val singleRow: Boolean,
    val injectionMode: String,
    val injectionModeLabel: String,
    val columns: List<MemoryColumn>,
)

data class MemoryTableDetail(
    val id: String,
    val name: String,
    val singleRow: Boolean,
    val uniqueKey: String,
    val injectionMode: String,
    val injectionModeLabel: String,
    val rowCount: Int,
    val columns: List<MemoryColumn>,
    val rules: String,
)

data class MemoryRow(
    val rowId: Long,
    val fields: Map<String, String>,
)

data class DeviceHudTable(
    val summary: MemoryTableSummary,
    val rows: List<MemoryRow>,
)

data class MemoryScheduleState(
    val state: String,
    val pending: Boolean,
    val processedLayers: Int,
    val totalLayers: Int,
    val unprocessedLayers: Int,
    val autoIntervalLayers: Int,
    val autoRefLayers: Int,
    val lastError: String?,
)

data class AssistResult(
    val kind: String,
    val name: String,
    val content: String,
)

private fun JSONArray?.objects(): List<JSONObject> {
    if (this == null) return emptyList()
    return (0 until length()).mapNotNull { optJSONObject(it) }
}

private fun JSONObject.optLongOrNull(key: String): Long? =
    if (isNull(key)) null else optLong(key)

private fun JSONObject.optIntOrNull(key: String): Int? =
    if (isNull(key)) null else optInt(key)

private fun JSONObject.optDoubleOrNull(key: String): Double? =
    if (isNull(key)) null else optDouble(key)

private fun JSONObject.optStringOrEmpty(key: String): String =
    if (isNull(key)) "" else optString(key)

private fun parseRole(obj: JSONObject?): RoleConfig {
    if (obj == null) return RoleConfig(null, "low")
    return RoleConfig(
        modelId = obj.optLongOrNull("model_id"),
        reasoningEffort = obj.optString("reasoning_effort", "low"),
    )
}

internal fun parseAiSnapshot(json: String): AiSnapshot {
    val root = JSONObject(json)
    val providers = root.optJSONArray("providers").objects().map { obj ->
        ProviderConfig(
            id = obj.getLong("id"),
            name = obj.optStringOrEmpty("name"),
            baseUrl = obj.optStringOrEmpty("base_url"),
            apiKey = obj.optStringOrEmpty("api_key"),
        )
    }
    val models = root.optJSONArray("models").objects().map { obj ->
        ModelConfigEntry(
            id = obj.getLong("id"),
            providerId = obj.getLong("provider_id"),
            model = obj.optStringOrEmpty("model"),
            providerName = obj.optStringOrEmpty("provider_name"),
        )
    }
    val rolesObj = root.optJSONObject("roles")
    val roles = RoleAssignments(
        chat = parseRole(rolesObj?.optJSONObject("chat")),
        memory = parseRole(rolesObj?.optJSONObject("memory")),
        assist = parseRole(rolesObj?.optJSONObject("assist")),
    )
    val personas = root.optJSONArray("personas").objects().map { obj ->
        PersonaSummary(
            id = obj.getLong("id"),
            name = obj.optStringOrEmpty("name"),
            content = obj.optStringOrEmpty("content"),
            opening = obj.optStringOrEmpty("opening"),
        )
    }
    val worldbooks = root.optJSONArray("worldbooks").objects().map { obj ->
        WorldbookSummary(
            id = obj.getLong("id"),
            name = obj.optStringOrEmpty("name"),
            content = obj.optStringOrEmpty("content"),
        )
    }
    val userCards = root.optJSONArray("user_cards").objects().map { obj ->
        UserCardSummary(
            id = obj.getLong("id"),
            name = obj.optStringOrEmpty("name"),
            content = obj.optStringOrEmpty("content"),
        )
    }
    val sessions = root.optJSONArray("sessions").objects().map { obj ->
        SessionSummary(
            id = obj.getLong("id"),
            name = obj.optStringOrEmpty("name"),
            personaId = obj.optLong("persona_id"),
            worldbookId = obj.optLongOrNull("worldbook_id"),
            userCardId = obj.optLongOrNull("user_card_id"),
            personaName = obj.optStringOrEmpty("persona_name"),
            worldbookName = if (obj.isNull("worldbook_name")) null else obj.optString("worldbook_name"),
            userCardName = if (obj.isNull("user_card_name")) null else obj.optString("user_card_name"),
        )
    }
    return AiSnapshot(
        providers = providers,
        models = models,
        roles = roles,
        personas = personas,
        worldbooks = worldbooks,
        userCards = userCards,
        sessions = sessions,
        autoIntervalLayers = root.optInt("auto_interval_layers", 2),
        autoRefLayers = root.optInt("auto_ref_layers", 3),
        contextBudget = root.optLong("context_budget", 500000L),
    )
}

internal fun parseControlRecord(obj: JSONObject, fallbackAction: String = ""): AiControlRecord? {
    val action = obj.optStringOrEmpty("action").ifBlank { fallbackAction }
    if (action.isBlank() || action == "stop") return null
    return AiControlRecord(
        action = action,
        ok = obj.optBoolean("ok", true),
        level = obj.optIntOrNull("level"),
        seconds = obj.optDoubleOrNull("seconds"),
        loop = obj.optBoolean("loop", false),
        steps = obj.optJSONArray("step_list").objects().map { step ->
            AiControlStep(
                strength = step.optDouble("strength", 0.0),
                seconds = step.optDouble("seconds", 0.0),
            )
        },
        error = if (obj.isNull("error")) null else obj.optStringOrEmpty("error"),
    )
}

internal fun parseMessages(json: String): List<ChatMessage> {
    val root = JSONObject(json)
    return root.optJSONArray("messages").objects().map { obj ->
        val rawControl = obj.optJSONArray("control")
        val controls = rawControl.objects().mapNotNull { parseControlRecord(it) }
        val legacyEmpty = rawControl == null || rawControl.length() == 0
        ChatMessage(
            id = obj.getLong("id"),
            role = obj.optStringOrEmpty("role"),
            content = obj.optStringOrEmpty("content"),
            isOpening = obj.optBoolean("is_opening", false),
            hasControl = obj.optBoolean("has_control", false) &&
                (controls.isNotEmpty() || legacyEmpty),
            controls = controls,
        )
    }
}

private fun cellText(value: Any?): String = when (value) {
    null, JSONObject.NULL -> ""
    is JSONObject, is JSONArray -> value.toString()
    else -> value.toString()
}

private fun parseColumns(array: JSONArray?): List<MemoryColumn> =
    array.objects().map { col ->
        MemoryColumn(
            name = col.optStringOrEmpty("name"),
            type = col.optString("type", "text"),
            required = col.optBoolean("required", false),
            maxLen = col.optIntOrNull("max_len"),
            defaultValue = cellText(col.opt("default")),
            format = if (col.isNull("format")) null else col.optString("format"),
            enumValues = col.optJSONArray("enum")?.let { enumArray ->
                (0 until enumArray.length()).map { enumArray.optString(it) }
            } ?: emptyList(),
            min = col.optLongOrNull("min"),
            max = col.optLongOrNull("max"),
        )
    }

internal fun parseMemoryTables(json: String): List<MemoryTableSummary> {
    val root = JSONObject(json)
    return root.optJSONArray("tables").objects().map { table ->
        MemoryTableSummary(
            id = table.optStringOrEmpty("id"),
            name = table.optStringOrEmpty("name"),
            rowCount = table.optInt("row_count", 0),
            singleRow = table.optBoolean("single_row", false),
            injectionMode = table.optStringOrEmpty("injection_mode"),
            injectionModeLabel = table.optStringOrEmpty("injection_mode_label"),
            columns = parseColumns(table.optJSONArray("columns")),
        )
    }
}

internal fun parseMemoryTableDetail(json: String): MemoryTableDetail {
    val root = JSONObject(json)
    return MemoryTableDetail(
        id = root.optStringOrEmpty("id"),
        name = root.optStringOrEmpty("name"),
        singleRow = root.optBoolean("single_row", false),
        uniqueKey = root.optStringOrEmpty("unique_key"),
        injectionMode = root.optStringOrEmpty("injection_mode"),
        injectionModeLabel = root.optStringOrEmpty("injection_mode_label"),
        rowCount = root.optInt("row_count", 0),
        columns = parseColumns(root.optJSONArray("columns")),
        rules = root.optStringOrEmpty("rules"),
    )
}

internal fun parseMemoryRows(json: String): List<MemoryRow> {
    val root = JSONObject(json)
    return root.optJSONArray("rows").objects().map { row ->
        val fields = linkedMapOf<String, String>()
        row.keys().forEach { key ->
            if (key != "row_id" && key != "updated_at" && key != "action") {
                fields[key] = cellText(row.opt(key))
            }
        }
        MemoryRow(rowId = row.getLong("row_id"), fields = fields)
    }
}

internal fun parseMemoryScheduleState(json: String): MemoryScheduleState {
    val root = JSONObject(json)
    return MemoryScheduleState(
        state = root.optString("state", "idle"),
        pending = root.optBoolean("pending", false),
        processedLayers = root.optInt("processed_layers", 0),
        totalLayers = root.optInt("total_layers", 0),
        unprocessedLayers = root.optInt("unprocessed_layers", 0),
        autoIntervalLayers = root.optInt("auto_interval_layers", 2),
        autoRefLayers = root.optInt("auto_ref_layers", 3),
        lastError = if (root.isNull("last_error")) null else root.optString("last_error"),
    )
}

internal fun coreErrorMessage(error: CoreException, fallback: String): String = when (error) {
    is CoreException.Ai -> error.v1.trim().ifEmpty { fallback }
    else -> error.message?.trim().orEmpty().ifEmpty { fallback }
}

/** AI 模型配置与单会话聊天状态；所有持久化与流式生成都经由 Rust 核心。 */
class AiState(
    private val bridge: CoreBridge,
    private val onControlApplied: () -> Unit = {},
    private val onDataChanged: () -> Unit = {},
) {
    private val ai: AiBridge = bridge.createAi { eventJson -> handleEvent(eventJson) }
    private var requestCounter = 0L
    private var activeRequestId: String? = null

    var snapshot by mutableStateOf(AiSnapshot())
        private set
    var configError by mutableStateOf<String?>(null)
        private set
    var fetchError by mutableStateOf<String?>(null)
        private set
    var activeSessionId by mutableStateOf<Long?>(null)
        private set
    var messages by mutableStateOf<List<ChatMessage>>(emptyList())
        private set
    var streamingText by mutableStateOf<String?>(null)
    var streamingControl by mutableStateOf(false)
        private set
    var streamingControls by mutableStateOf<List<AiControlRecord>>(emptyList())
        private set
    var isStreaming by mutableStateOf(false)
        private set
    var chatError by mutableStateOf<String?>(null)
        private set
    var memoryTables by mutableStateOf<List<MemoryTableSummary>>(emptyList())
        private set
    var selectedMemoryTableId by mutableStateOf<String?>(null)
        private set
    var memoryTableDetail by mutableStateOf<MemoryTableDetail?>(null)
        private set
    var memoryRows by mutableStateOf<List<MemoryRow>>(emptyList())
        private set
    var memoryError by mutableStateOf<String?>(null)
        private set
    var memoryStatus by mutableStateOf<String?>(null)
        private set
    var memorySchedule by mutableStateOf<MemoryScheduleState?>(null)
        private set
    var memoryRevision by mutableStateOf(0)
        private set
    var deviceHudTables by mutableStateOf<List<DeviceHudTable>>(emptyList())
        private set
    var deviceHudError by mutableStateOf<String?>(null)
        private set
    var memoryUpdating by mutableStateOf(false)
        private set
    val memoryBusy: Boolean
        get() = memoryUpdating || memorySchedule?.state == "running"

    val memoryPending: Boolean
        get() = memorySchedule?.state == "pending"
    var sessionError by mutableStateOf<String?>(null)
        private set
    var libraryError by mutableStateOf<String?>(null)
        private set
    var assistGenerating by mutableStateOf(false)
        private set
    var assistError by mutableStateOf<String?>(null)
        private set
    var assistResult by mutableStateOf<AssistResult?>(null)
        private set

    init {
        refresh()
    }

    fun refresh() {
        try {
            snapshot = parseAiSnapshot(ai.getStateJson())
            configError = null
        } catch (error: CoreException) {
            configError = coreErrorMessage(error, "读取模型配置失败")
        }
    }

    /** 同步拉取远端数据后刷新模型配置、卡片、会话与当前会话消息/记忆表。 */
    fun refreshAfterSync() {
        refresh()
        val sessionId = activeSessionId
        if (sessionId == null) return
        if (snapshot.sessions.none { it.id == sessionId }) {
            activeSessionId = null
            messages = emptyList()
            memoryTables = emptyList()
            selectedMemoryTableId = null
            memoryTableDetail = null
            memoryRows = emptyList()
            memorySchedule = null
            deviceHudTables = emptyList()
            snapshot.sessions.lastOrNull()?.let { selectSession(it.id) }
            return
        }
        try {
            messages = parseMessages(ai.messagesJson(sessionId))
        } catch (error: CoreException) {
            chatError = coreErrorMessage(error, "读取消息失败")
        }
        loadMemoryTables()
        loadDeviceHudMemory()
    }

    private fun configAction(fallback: String, action: () -> String): Boolean {
        return try {
            snapshot = parseAiSnapshot(action())
            configError = null
            onDataChanged()
            true
        } catch (error: CoreException) {
            configError = coreErrorMessage(error, fallback)
            false
        }
    }

    fun saveProvider(
        id: Long?,
        name: String,
        baseUrl: String,
        apiKey: String,
        models: List<String>,
    ): Boolean = configAction("保存供应商失败") {
        ai.saveProvider(id, name, baseUrl, apiKey, models)
    }

    fun deleteProvider(id: Long): Boolean = configAction("删除供应商失败") {
        ai.deleteProvider(id)
    }

    fun removeModel(id: Long): Boolean = configAction("移除模型失败") {
        ai.removeModel(id)
    }

    suspend fun fetchModels(baseUrl: String, apiKey: String): List<String>? {
        return try {
            val models = withContext(Dispatchers.IO) { ai.fetchModels(baseUrl, apiKey) }
            fetchError = null
            models
        } catch (error: CoreException) {
            fetchError = coreErrorMessage(error, "获取模型列表失败")
            null
        }
    }

    fun setRole(roleKey: String, modelId: Long?, effort: String): Boolean {
        val role = JSONObject()
            .put("model_id", modelId ?: JSONObject.NULL)
            .put("reasoning_effort", effort)
        val rolesJson = JSONObject().put(roleKey, role).toString()
        return configAction("保存角色模型失败") { ai.setRolesJson(rolesJson) }
    }

    fun setReasoningEffort(effort: String): Boolean =
        configAction("保存思考强度失败") { ai.setReasoningEffort(effort) }

    fun saveMemorySettings(intervalLayers: Int, refLayers: Int, contextBudget: Long): Boolean {
        if (intervalLayers < 1) {
            configError = "自动整理间隔层数必须为不小于 1 的整数"
            return false
        }
        if (refLayers < 1) {
            configError = "整理参考层数必须为不小于 1 的整数"
            return false
        }
        if (contextBudget <= 0) {
            configError = "上下文预算必须为正整数（tokens）"
            return false
        }
        return try {
            ai.setMemorySchedule(intervalLayers.toLong(), refLayers.toLong())
            snapshot = parseAiSnapshot(ai.setContextBudget(contextBudget))
            configError = null
            onDataChanged()
            true
        } catch (error: CoreException) {
            configError = coreErrorMessage(error, "保存记忆设置失败")
            refresh()
            false
        }
    }

    fun loadMemoryTables() {
        val sessionId = activeSessionId ?: run {
            memoryTables = emptyList()
            selectedMemoryTableId = null
            memoryTableDetail = null
            memoryRows = emptyList()
            memorySchedule = null
            return
        }
        try {
            val tables = parseMemoryTables(ai.memoryListTables(sessionId))
            memoryTables = tables
            val selected = selectedMemoryTableId?.takeIf { id -> tables.any { it.id == id } }
                ?: tables.firstOrNull()?.id
            selectedMemoryTableId = selected
            memorySchedule = parseMemoryScheduleState(ai.memoryScheduleState(sessionId))
            if (selected != null) {
                loadMemoryTable(selected)
            } else {
                memoryTableDetail = null
                memoryRows = emptyList()
            }
            memoryError = null
        } catch (error: CoreException) {
            memoryError = coreErrorMessage(error, "读取记忆表失败")
        }
    }

    fun selectMemoryTable(tableId: String) {
        selectedMemoryTableId = tableId
        loadMemoryTable(tableId)
    }

    private fun loadMemoryTable(tableId: String) {
        val sessionId = activeSessionId ?: return
        try {
            val detail = parseMemoryTableDetail(ai.memoryDescribeTable(sessionId, tableId))
            val rows = parseMemoryRows(ai.memoryTableRows(sessionId, tableId))
            memoryTableDetail = detail
            memoryRows = rows
            memoryTables = memoryTables.map { table ->
                if (table.id == tableId) {
                    table.copy(
                        rowCount = detail.rowCount,
                        injectionMode = detail.injectionMode,
                        injectionModeLabel = detail.injectionModeLabel,
                    )
                } else {
                    table
                }
            }
            memoryError = null
        } catch (error: CoreException) {
            memoryError = coreErrorMessage(error, "读取记忆表失败")
        }
    }

    fun refreshMemory() {
        loadMemoryTables()
    }

    /** 读取当前会话全部记忆表与行，供设备状态栏展示。 */
    fun loadDeviceHudMemory() {
        val sessionId = activeSessionId ?: run {
            deviceHudTables = emptyList()
            deviceHudError = null
            return
        }
        try {
            val tables = parseMemoryTables(ai.memoryListTables(sessionId))
            deviceHudTables = tables.map { table ->
                DeviceHudTable(
                    summary = table,
                    rows = parseMemoryRows(ai.memoryTableRows(sessionId, table.id)),
                )
            }
            deviceHudError = null
        } catch (error: CoreException) {
            deviceHudError = coreErrorMessage(error, "读取记忆表失败")
        }
    }

    private fun buildMemoryRow(
        rowId: Long?,
        values: Map<String, String>,
        detail: MemoryTableDetail,
    ): JSONObject {
        val row = JSONObject()
        if (rowId != null) row.put("row_id", rowId)
        detail.columns.forEach { column ->
            row.put(column.name, typedMemoryValue(values[column.name].orEmpty(), column))
        }
        return row
    }

    fun saveMemoryRow(rowId: Long, values: Map<String, String>): Boolean {
        val sessionId = activeSessionId ?: return false
        val tableId = selectedMemoryTableId ?: return false
        val detail = memoryTableDetail ?: return false
        return try {
            val rowsJson = JSONArray().put(buildMemoryRow(rowId, values, detail)).toString()
            ai.memoryUpsertRows(sessionId, tableId, rowsJson)
            loadMemoryTable(tableId)
            memoryStatus = "已保存：${detail.name}"
            memoryError = null
            onDataChanged()
            true
        } catch (error: CoreException) {
            memoryError = coreErrorMessage(error, "保存记忆表失败")
            false
        }
    }

    fun addMemoryRow(values: Map<String, String>): Boolean {
        val sessionId = activeSessionId ?: return false
        val tableId = selectedMemoryTableId ?: return false
        val detail = memoryTableDetail ?: return false
        return try {
            val rowsJson = JSONArray().put(buildMemoryRow(null, values, detail)).toString()
            ai.memoryInsertRows(sessionId, tableId, rowsJson)
            loadMemoryTable(tableId)
            memoryStatus = "已新增行：${detail.name}"
            memoryError = null
            onDataChanged()
            true
        } catch (error: CoreException) {
            memoryError = coreErrorMessage(error, "新增记忆表行失败")
            false
        }
    }

    fun deleteMemoryRow(rowId: Long): Boolean {
        val sessionId = activeSessionId ?: return false
        val tableId = selectedMemoryTableId ?: return false
        val detail = memoryTableDetail ?: return false
        return try {
            ai.memoryDeleteRows(sessionId, tableId, listOf(rowId))
            loadMemoryTable(tableId)
            memoryStatus = "已删除第 $rowId 行"
            memoryError = null
            onDataChanged()
            true
        } catch (error: CoreException) {
            memoryError = coreErrorMessage(error, "删除记忆表行失败")
            false
        }
    }

    fun setMemoryInjectionMode(mode: String): Boolean {
        val sessionId = activeSessionId ?: return false
        val tableId = selectedMemoryTableId ?: return false
        return try {
            ai.memorySetInjectionMode(sessionId, tableId, mode)
            loadMemoryTable(tableId)
            memoryStatus = "注入方式已保存"
            memoryError = null
            onDataChanged()
            true
        } catch (error: CoreException) {
            memoryError = coreErrorMessage(error, "保存注入方式失败")
            false
        }
    }

    suspend fun updateMemoryNow() {
        val sessionId = activeSessionId ?: return
        if (memoryUpdating) return
        memoryUpdating = true
        memoryStatus = "正在整理记忆…"
        memoryError = null
        val requestId = "android-memory-${System.currentTimeMillis()}-${requestCounter++}"
        try {
            withContext(Dispatchers.IO) {
                ai.updateMemoryNow(sessionId, requestId)
            }
            memoryStatus = "记忆整理完成"
            memoryRevision += 1
            loadMemoryTables()
            onDataChanged()
        } catch (error: CoreException) {
            memoryError = coreErrorMessage(error, "记忆整理失败")
            memoryStatus = null
        } finally {
            memoryUpdating = false
        }
    }

    suspend fun skipPendingMemoryUpdate() {
        val sessionId = activeSessionId ?: return
        try {
            withContext(Dispatchers.IO) { ai.skipPendingMemoryUpdate(sessionId) }
            memoryStatus = "已跳过待整理记忆"
            memoryError = null
            loadMemoryTables()
            onDataChanged()
        } catch (error: CoreException) {
            memoryError = coreErrorMessage(error, "跳过记忆整理失败")
        }
    }

    private fun typedMemoryValue(raw: String, column: MemoryColumn): Any {
        if (column.type == "int") {
            val trimmed = raw.trim()
            if (trimmed.matches(Regex("-?\\d+"))) {
                trimmed.toLongOrNull()?.let { return it }
            }
        }
        return raw
    }

    fun ensureSession() {
        refresh()
        val sessions = snapshot.sessions
        if (activeSessionId != null && sessions.none { it.id == activeSessionId }) {
            activeSessionId = null
            messages = emptyList()
        }
        if (sessions.isNotEmpty() && activeSessionId == null) {
            selectSession(sessions.last().id)
        }
    }

    fun createDefaultSession() {
        try {
            var current = snapshot
            val userCardId = current.userCards.firstOrNull()?.id ?: run {
                current = parseAiSnapshot(ai.createUserCard("我", "普通用户"))
                current.userCards.first().id
            }
            val personaId = current.personas.firstOrNull()?.id ?: run {
                chatError = "没有可用的人设"
                return
            }
            val updated = parseAiSnapshot(
                ai.createSession("新会话", personaId, null, userCardId),
            )
            snapshot = updated
            val sessionId = updated.sessions.last().id
            activeSessionId = sessionId
            messages = parseMessages(ai.messagesJson(sessionId))
            chatError = null
            onDataChanged()
        } catch (error: CoreException) {
            chatError = coreErrorMessage(error, "创建会话失败")
        }
    }

    fun createSession(
        name: String?,
        personaId: Long,
        worldbookId: Long?,
        userCardId: Long,
    ): Boolean {
        return try {
            val updated = parseAiSnapshot(
                ai.createSession(name?.trim()?.ifEmpty { null }, personaId, worldbookId, userCardId),
            )
            snapshot = updated
            val sessionId = updated.sessions.maxByOrNull { it.id }?.id
            if (sessionId != null) {
                activeSessionId = sessionId
                messages = parseMessages(ai.messagesJson(sessionId))
            }
            sessionError = null
            chatError = null
            onDataChanged()
            true
        } catch (error: CoreException) {
            sessionError = coreErrorMessage(error, "创建会话失败")
            false
        }
    }

    fun renameSession(sessionId: Long, name: String): Boolean {
        return try {
            snapshot = parseAiSnapshot(ai.renameSession(sessionId, name))
            sessionError = null
            onDataChanged()
            true
        } catch (error: CoreException) {
            sessionError = coreErrorMessage(error, "重命名会话失败")
            false
        }
    }

    fun deleteSession(sessionId: Long): Boolean {
        return try {
            val updated = parseAiSnapshot(ai.deleteSession(sessionId))
            snapshot = updated
            if (activeSessionId == sessionId) {
                activeSessionId = null
                messages = emptyList()
                val next = updated.sessions.lastOrNull()
                if (next != null) selectSession(next.id)
            }
            sessionError = null
            onDataChanged()
            true
        } catch (error: CoreException) {
            sessionError = coreErrorMessage(error, "删除会话失败")
            false
        }
    }

    fun selectSession(sessionId: Long) {
        activeSessionId = sessionId
        memoryTables = emptyList()
        selectedMemoryTableId = null
        memoryTableDetail = null
        memoryRows = emptyList()
        memorySchedule = null
        memoryError = null
        deviceHudTables = emptyList()
        deviceHudError = null
        try {
            messages = parseMessages(ai.messagesJson(sessionId))
            chatError = null
            sessionError = null
        } catch (error: CoreException) {
            chatError = coreErrorMessage(error, "读取消息失败")
        }
    }

    fun savePersona(id: Long?, name: String, content: String, opening: String): Boolean =
        libraryAction("保存人设卡失败") {
            if (id == null) {
                ai.createPersona(name, content, opening)
            } else {
                ai.updatePersona(id, name, content, opening)
            }
        }

    fun deletePersona(id: Long): Boolean = libraryAction("删除人设卡失败") {
        ai.deletePersona(id)
    }

    fun saveWorldbook(id: Long?, name: String, content: String): Boolean =
        libraryAction("保存世界书失败") {
            if (id == null) {
                ai.createWorldbook(name, content)
            } else {
                ai.updateWorldbook(id, name, content)
            }
        }

    fun deleteWorldbook(id: Long): Boolean = libraryAction("删除世界书失败") {
        ai.deleteWorldbook(id)
    }

    fun saveUserCard(id: Long?, name: String, content: String): Boolean =
        libraryAction("保存主角卡失败") {
            if (id == null) {
                ai.createUserCard(name, content)
            } else {
                ai.updateUserCard(id, name, content)
            }
        }

    fun deleteUserCard(id: Long): Boolean = libraryAction("删除主角卡失败") {
        ai.deleteUserCard(id)
    }

    private fun libraryAction(fallback: String, action: () -> String): Boolean {
        return try {
            snapshot = parseAiSnapshot(action())
            libraryError = null
            onDataChanged()
            true
        } catch (error: CoreException) {
            libraryError = coreErrorMessage(error, fallback)
            false
        }
    }

    /** 调用「辅助写卡」角色生成或润色卡片，结果暂存供预览、编辑与保存。 */
    suspend fun assistWrite(
        kind: String,
        name: String,
        content: String,
        request: String,
    ): AssistResult? {
        if (assistGenerating) return null
        assistGenerating = true
        assistError = null
        assistResult = null
        return try {
            val raw = withContext(Dispatchers.IO) {
                ai.assistWrite(kind, name, content, request)
            }
            val obj = JSONObject(raw)
            val result = AssistResult(
                kind = kind,
                name = obj.optString("name"),
                content = obj.optString("content"),
            )
            assistResult = result
            result
        } catch (error: CoreException) {
            assistError = coreErrorMessage(error, "AI 辅助写卡失败")
            null
        } finally {
            assistGenerating = false
        }
    }

    fun clearAssist() {
        assistResult = null
        assistError = null
    }

    private suspend fun runGeneration(
        fallback: String,
        userText: String? = null,
        call: suspend (sessionId: Long, requestId: String) -> String,
    ) {
        val sessionId = activeSessionId ?: return
        if (isStreaming || memoryBusy) return
        if (userText != null) {
            messages = messages + ChatMessage(
                id = -2,
                role = "user",
                content = userText,
                isOpening = false,
                hasControl = false,
            )
        }
        isStreaming = true
        streamingText = ""
        streamingControl = false
        streamingControls = emptyList()
        chatError = null
        val requestId = "android-${System.currentTimeMillis()}-${requestCounter++}"
        activeRequestId = requestId
        try {
            val result = withContext(Dispatchers.IO) { call(sessionId, requestId) }
            messages = parseMessages(result)
            streamingText = null
            onDataChanged()
        } catch (error: CoreException) {
            chatError = coreErrorMessage(error, fallback)
            streamingText = null
            try {
                messages = parseMessages(ai.messagesJson(sessionId))
            } catch (_: CoreException) {
                // 保留已有消息快照
            }
        } finally {
            activeRequestId = null
            streamingControl = false
            streamingControls = emptyList()
            isStreaming = false
        }
    }

    suspend fun sendMessage(text: String) {
        val content = text.trim()
        if (content.isEmpty()) return
        runGeneration("发送消息失败", userText = content) { sessionId, requestId ->
            ai.sendMessage(sessionId, content, requestId)
        }
    }

    suspend fun regenerateLast() {
        runGeneration("重新生成失败") { sessionId, requestId ->
            ai.regenerateLast(sessionId, requestId)
        }
    }

    suspend fun stopGeneration() {
        val sessionId = activeSessionId ?: return
        try {
            withContext(Dispatchers.IO) { ai.stopGeneration(sessionId) }
        } catch (error: CoreException) {
            chatError = coreErrorMessage(error, "停止生成失败")
        }
    }

    private fun handleEvent(eventJson: String) {
        try {
            val event = JSONObject(eventJson)
            when (event.optString("type")) {
                "delta" -> {
                    streamingText = (streamingText ?: "") + event.optString("content")
                }
                "done" -> {
                    streamingText = event.optString("content")
                }
                "control_applied" -> {
                    onControlApplied()
                    if (
                        event.optLong("session_id") == activeSessionId &&
                        activeRequestId != null &&
                        event.optString("request_id") == activeRequestId
                    ) {
                        val result = event.optJSONObject("result")
                        if (result != null && result.optBoolean("ok", true)) {
                            val record = parseControlRecord(result, event.optStringOrEmpty("action"))
                            if (record != null) {
                                streamingControl = true
                                streamingControls = streamingControls + record
                            }
                        }
                    }
                }
                "error" -> {
                    chatError = event.optString("message").ifBlank { "生成失败" }
                    streamingText = null
                    isStreaming = false
                }
                "memory_update_started" -> {
                    memoryUpdating = true
                    memoryStatus = "正在整理记忆…"
                    memorySchedule = memorySchedule?.copy(state = "running", pending = false)
                }
                "memory_update_succeeded" -> {
                    memoryUpdating = false
                    memoryStatus = "记忆整理完成"
                    memoryError = null
                    memorySchedule = memorySchedule?.copy(state = "idle", pending = false)
                    if (event.optLong("session_id") == activeSessionId) memoryRevision += 1
                }
                "memory_update_failed" -> {
                    memoryUpdating = false
                    memoryError = event.optString("message").ifBlank { "记忆整理失败" }
                    memoryStatus = null
                    memorySchedule = memorySchedule?.copy(state = "failed", pending = false)
                }
                "compression_started" -> {
                    val attempt = event.optInt("attempt", 1)
                    memoryUpdating = true
                    memoryStatus = "正在压缩记忆表…（第 $attempt/2 次）"
                }
                "compression_succeeded" -> {
                    memoryUpdating = false
                    memoryStatus = "记忆表压缩完成"
                    memoryError = null
                    if (event.optLong("session_id") == activeSessionId) memoryRevision += 1
                }
                "compression_failed" -> {
                    memoryUpdating = false
                    memoryError = event.optString("message").ifBlank { "压缩记忆表失败" }
                    memoryStatus = null
                }
            }
        } catch (_: Exception) {
            // 忽略无法解析的事件
        }
    }
}
