package com.pulsemuse.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.pulsemuse.android.AiState
import kotlinx.coroutines.launch

enum class RoleLibraryTab(
    val label: String,
    val key: String,
    val testTag: String,
    val assistKind: String,
) {
    PERSONA("人设卡", "persona", "role-tab-persona", "persona"),
    USER_CARD("主角卡", "user-card", "role-tab-user-card", "user_card"),
    WORLDBOOK("世界书", "worldbook", "role-tab-worldbook", "worldbook"),
}

private data class CardEditorTarget(
    val tab: RoleLibraryTab,
    val id: Long?,
    val name: String,
    val content: String,
    val opening: String,
)

private data class CardDeleteTarget(
    val tab: RoleLibraryTab,
    val id: Long,
    val name: String,
)

@Composable
fun RoleLibrarySection(ai: AiState, modifier: Modifier = Modifier) {
    var tab by remember { mutableStateOf(RoleLibraryTab.PERSONA) }
    var editor by remember { mutableStateOf<CardEditorTarget?>(null) }
    var deleting by remember { mutableStateOf<CardDeleteTarget?>(null) }
    var assistOpen by remember { mutableStateOf(false) }

    Column(modifier = modifier.testTag("role-library")) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            RoleLibraryTab.entries.forEach { entry ->
                FilterChip(
                    modifier = Modifier.testTag(entry.testTag),
                    selected = tab == entry,
                    onClick = {
                        tab = entry
                        editor = null
                        deleting = null
                        assistOpen = false
                        ai.clearAssist()
                    },
                    label = { Text(entry.label) },
                )
            }
        }

        ai.libraryError?.let { error ->
            Text(
                error,
                color = MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.padding(top = 4.dp).testTag("role-library-error"),
            )
        }

        val activeEditor = editor
        val activeDelete = deleting
        when {
            activeEditor != null -> CardEditorPanel(
                ai = ai,
                target = activeEditor,
                onDismiss = { editor = null },
            )
            activeDelete != null -> CardDeletePanel(
                ai = ai,
                target = activeDelete,
                onDismiss = { deleting = null },
            )
            assistOpen -> AssistPanel(
                ai = ai,
                initialTab = tab,
                onClose = {
                    assistOpen = false
                    ai.clearAssist()
                },
                onSaved = { savedTab ->
                    tab = savedTab
                    assistOpen = false
                    ai.clearAssist()
                },
            )
            else -> {
                Row(
                    modifier = Modifier.padding(top = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Button(
                        onClick = { editor = CardEditorTarget(tab, null, "", "", "") },
                        modifier = Modifier.testTag("role-add"),
                    ) {
                        Text("新增${tab.label}")
                    }
                    OutlinedButton(
                        onClick = {
                            ai.clearAssist()
                            assistOpen = true
                        },
                        modifier = Modifier.testTag("role-assist-open"),
                    ) {
                        Text("AI 辅助写卡")
                    }
                }

                when (tab) {
                    RoleLibraryTab.PERSONA -> {
                        if (ai.snapshot.personas.isEmpty()) {
                            EmptyLibraryHint("还没有人设卡")
                        }
                        ai.snapshot.personas.forEach { persona ->
                            LibraryCardRow(
                                tab = tab,
                                id = persona.id,
                                name = persona.name,
                                preview = persona.content,
                                onEdit = {
                                    editor = CardEditorTarget(
                                        tab,
                                        persona.id,
                                        persona.name,
                                        persona.content,
                                        persona.opening,
                                    )
                                },
                                onDelete = {
                                    deleting = CardDeleteTarget(tab, persona.id, persona.name)
                                },
                            )
                        }
                    }
                    RoleLibraryTab.USER_CARD -> {
                        if (ai.snapshot.userCards.isEmpty()) {
                            EmptyLibraryHint("还没有主角卡")
                        }
                        ai.snapshot.userCards.forEach { card ->
                            LibraryCardRow(
                                tab = tab,
                                id = card.id,
                                name = card.name,
                                preview = card.content,
                                onEdit = {
                                    editor = CardEditorTarget(
                                        tab,
                                        card.id,
                                        card.name,
                                        card.content,
                                        "",
                                    )
                                },
                                onDelete = {
                                    deleting = CardDeleteTarget(tab, card.id, card.name)
                                },
                            )
                        }
                    }
                    RoleLibraryTab.WORLDBOOK -> {
                        if (ai.snapshot.worldbooks.isEmpty()) {
                            EmptyLibraryHint("还没有世界书")
                        }
                        ai.snapshot.worldbooks.forEach { worldbook ->
                            LibraryCardRow(
                                tab = tab,
                                id = worldbook.id,
                                name = worldbook.name,
                                preview = worldbook.content,
                                onEdit = {
                                    editor = CardEditorTarget(
                                        tab,
                                        worldbook.id,
                                        worldbook.name,
                                        worldbook.content,
                                        "",
                                    )
                                },
                                onDelete = {
                                    deleting = CardDeleteTarget(tab, worldbook.id, worldbook.name)
                                },
                            )
                        }
                    }
                }
            }
        }
    }
}

private data class AssistPick(
    val id: Long,
    val name: String,
    val content: String,
    val opening: String = "",
)

private fun effortLabel(effort: String): String = when (effort) {
    "none" -> "无"
    "low" -> "低"
    "medium" -> "中"
    "high" -> "高"
    else -> effort
}

@Composable
private fun AssistPanel(
    ai: AiState,
    initialTab: RoleLibraryTab,
    onClose: () -> Unit,
    onSaved: (RoleLibraryTab) -> Unit,
) {
    var kindTab by remember { mutableStateOf(initialTab) }
    var mode by remember { mutableStateOf("generate") }
    var name by remember { mutableStateOf("") }
    var content by remember { mutableStateOf("") }
    var request by remember { mutableStateOf("") }
    var resultOpening by remember { mutableStateOf("") }
    val scope = rememberCoroutineScope()
    val result = ai.assistResult?.takeIf { it.kind == kindTab.assistKind }
    var resultName by remember(result) { mutableStateOf(result?.name ?: "") }
    var resultContent by remember(result) { mutableStateOf(result?.content ?: "") }
    val assistRole = ai.snapshot.roles.assist
    val assistModel = ai.snapshot.models.firstOrNull { it.id == assistRole.modelId }?.model
    val picks = when (kindTab) {
        RoleLibraryTab.PERSONA -> ai.snapshot.personas.map {
            AssistPick(it.id, it.name, it.content, it.opening)
        }
        RoleLibraryTab.USER_CARD -> ai.snapshot.userCards.map {
            AssistPick(it.id, it.name, it.content)
        }
        RoleLibraryTab.WORLDBOOK -> ai.snapshot.worldbooks.map {
            AssistPick(it.id, it.name, it.content)
        }
    }

    Card(
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 8.dp)
            .testTag("assist-panel"),
    ) {
        Column(
            modifier = Modifier.padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text("AI 辅助写卡", style = MaterialTheme.typography.titleMedium)
            Text(
                "使用辅助写卡角色：${assistModel ?: "未配置模型"}（思考强度：${effortLabel(assistRole.reasoningEffort)}）",
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.testTag("assist-role-hint"),
            )
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                RoleLibraryTab.entries.forEach { entry ->
                    FilterChip(
                        selected = kindTab == entry,
                        onClick = {
                            kindTab = entry
                            ai.clearAssist()
                        },
                        label = { Text(entry.label) },
                        modifier = Modifier.testTag("assist-kind-${entry.assistKind}"),
                    )
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                FilterChip(
                    selected = mode == "generate",
                    onClick = { mode = "generate" },
                    label = { Text("生成") },
                    modifier = Modifier.testTag("assist-mode-generate"),
                )
                FilterChip(
                    selected = mode == "polish",
                    onClick = { mode = "polish" },
                    label = { Text("润色") },
                    modifier = Modifier.testTag("assist-mode-polish"),
                )
            }
            if (mode == "polish" && picks.isNotEmpty()) {
                Text("从角色库选择要润色的${kindTab.label}", style = MaterialTheme.typography.labelMedium)
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    picks.forEach { pick ->
                        TextButton(
                            onClick = {
                                name = pick.name
                                content = pick.content
                                resultOpening = pick.opening
                            },
                            modifier = Modifier.testTag("assist-pick-${kindTab.assistKind}-${pick.id}"),
                        ) {
                            Text(pick.name)
                        }
                    }
                }
            }
            OutlinedTextField(
                value = name,
                onValueChange = { name = it },
                label = { Text("名称（可选）") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth().testTag("assist-name"),
            )
            OutlinedTextField(
                value = content,
                onValueChange = { content = it },
                label = { Text(if (mode == "polish") "现有内容" else "参考草稿（可选）") },
                minLines = 2,
                maxLines = 4,
                modifier = Modifier.fillMaxWidth().testTag("assist-content"),
            )
            OutlinedTextField(
                value = request,
                onValueChange = { request = it },
                label = { Text(if (mode == "polish") "润色要求（可选）" else "写作要求") },
                minLines = 2,
                maxLines = 4,
                modifier = Modifier.fillMaxWidth().testTag("assist-request"),
            )
            ai.assistError?.let { error ->
                Text(
                    error,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.testTag("assist-error"),
                )
            }
            ai.libraryError?.let { error ->
                Text(
                    error,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.testTag("assist-save-error"),
                )
            }
            Button(
                onClick = {
                    scope.launch {
                        ai.assistWrite(
                            kindTab.assistKind,
                            name.trim(),
                            content.trim(),
                            request.trim(),
                        )
                    }
                },
                enabled = !ai.assistGenerating &&
                    if (mode == "polish") content.isNotBlank() else request.isNotBlank(),
                modifier = Modifier.testTag("assist-generate"),
            ) {
                Text(if (ai.assistGenerating) "生成中…" else "生成")
            }
            if (result != null) {
                Text("生成结果（可编辑后保存）", style = MaterialTheme.typography.labelLarge)
                OutlinedTextField(
                    value = resultName,
                    onValueChange = { resultName = it },
                    label = { Text("名称") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth().testTag("assist-result-name"),
                )
                OutlinedTextField(
                    value = resultContent,
                    onValueChange = { resultContent = it },
                    label = { Text("内容") },
                    minLines = 3,
                    maxLines = 6,
                    modifier = Modifier.fillMaxWidth().testTag("assist-result-content"),
                )
                if (kindTab == RoleLibraryTab.PERSONA) {
                    OutlinedTextField(
                        value = resultOpening,
                        onValueChange = { resultOpening = it },
                        label = { Text("开场白（可选）") },
                        minLines = 2,
                        maxLines = 4,
                        modifier = Modifier.fillMaxWidth().testTag("assist-result-opening"),
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.End,
                ) {
                    TextButton(
                        onClick = { ai.clearAssist() },
                        modifier = Modifier.testTag("assist-discard"),
                    ) {
                        Text("放弃")
                    }
                    Button(
                        onClick = {
                            val saved = when (kindTab) {
                                RoleLibraryTab.PERSONA ->
                                    ai.savePersona(null, resultName, resultContent, resultOpening)
                                RoleLibraryTab.USER_CARD ->
                                    ai.saveUserCard(null, resultName, resultContent)
                                RoleLibraryTab.WORLDBOOK ->
                                    ai.saveWorldbook(null, resultName, resultContent)
                            }
                            if (saved) onSaved(kindTab)
                        },
                        modifier = Modifier.testTag("assist-save"),
                    ) {
                        Text("保存到角色库")
                    }
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.End,
            ) {
                TextButton(
                    onClick = onClose,
                    modifier = Modifier.testTag("assist-close"),
                ) {
                    Text("关闭")
                }
            }
        }
    }
}

@Composable
private fun EmptyLibraryHint(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.bodySmall,
        modifier = Modifier.padding(top = 8.dp),
    )
}

@Composable
private fun LibraryCardRow(
    tab: RoleLibraryTab,
    id: Long,
    name: String,
    preview: String,
    onEdit: () -> Unit,
    onDelete: () -> Unit,
) {
    Card(
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 8.dp)
            .testTag("role-item-${tab.key}-$id"),
    ) {
        Column(modifier = Modifier.padding(12.dp)) {
            Text(name, style = MaterialTheme.typography.titleSmall)
            if (preview.isNotBlank()) {
                Text(
                    preview,
                    style = MaterialTheme.typography.bodySmall,
                    maxLines = 2,
                    modifier = Modifier.padding(top = 2.dp),
                )
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                TextButton(
                    onClick = onEdit,
                    modifier = Modifier.testTag("role-edit-${tab.key}-$id"),
                ) {
                    Text("编辑")
                }
                TextButton(
                    onClick = onDelete,
                    modifier = Modifier.testTag("role-delete-${tab.key}-$id"),
                ) {
                    Text("删除")
                }
            }
        }
    }
}

@Composable
private fun CardEditorPanel(
    ai: AiState,
    target: CardEditorTarget,
    onDismiss: () -> Unit,
) {
    var name by remember(target) { mutableStateOf(target.name) }
    var content by remember(target) { mutableStateOf(target.content) }
    var opening by remember(target) { mutableStateOf(target.opening) }
    val isPersona = target.tab == RoleLibraryTab.PERSONA
    val title = if (target.id == null) "新增${target.tab.label}" else "编辑${target.tab.label}"

    Card(
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 8.dp)
            .testTag("role-editor"),
    ) {
        Column(
            modifier = Modifier.padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(title, style = MaterialTheme.typography.titleMedium)
            OutlinedTextField(
                value = name,
                onValueChange = { name = it },
                label = { Text("名称") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth().testTag("role-editor-name"),
            )
            OutlinedTextField(
                value = content,
                onValueChange = { content = it },
                label = { Text("内容") },
                minLines = 3,
                maxLines = 6,
                modifier = Modifier.fillMaxWidth().testTag("role-editor-content"),
            )
            if (isPersona) {
                OutlinedTextField(
                    value = opening,
                    onValueChange = { opening = it },
                    label = { Text("开场白（可选）") },
                    minLines = 2,
                    maxLines = 4,
                    modifier = Modifier.fillMaxWidth().testTag("role-editor-opening"),
                )
            }
            ai.libraryError?.let { error ->
                Text(
                    error,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.testTag("role-editor-error"),
                )
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.End,
            ) {
                TextButton(
                    onClick = onDismiss,
                    modifier = Modifier.testTag("role-editor-cancel"),
                ) {
                    Text("取消")
                }
                TextButton(
                    onClick = {
                        val saved = when (target.tab) {
                            RoleLibraryTab.PERSONA ->
                                ai.savePersona(target.id, name, content, opening)
                            RoleLibraryTab.USER_CARD ->
                                ai.saveUserCard(target.id, name, content)
                            RoleLibraryTab.WORLDBOOK ->
                                ai.saveWorldbook(target.id, name, content)
                        }
                        if (saved) onDismiss()
                    },
                    modifier = Modifier.testTag("role-editor-save"),
                ) {
                    Text("保存")
                }
            }
        }
    }
}

@Composable
private fun CardDeletePanel(
    ai: AiState,
    target: CardDeleteTarget,
    onDismiss: () -> Unit,
) {
    Card(
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 8.dp)
            .testTag("role-delete-panel"),
    ) {
        Column(
            modifier = Modifier.padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text("删除${target.tab.label}", style = MaterialTheme.typography.titleMedium)
            Text("确定删除「${target.name}」吗？")
            ai.libraryError?.let { error ->
                Text(
                    error,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.testTag("role-delete-error"),
                )
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.End,
            ) {
                TextButton(
                    onClick = onDismiss,
                    modifier = Modifier.testTag("role-delete-cancel"),
                ) {
                    Text("取消")
                }
                TextButton(
                    onClick = {
                        val deleted = when (target.tab) {
                            RoleLibraryTab.PERSONA -> ai.deletePersona(target.id)
                            RoleLibraryTab.USER_CARD -> ai.deleteUserCard(target.id)
                            RoleLibraryTab.WORLDBOOK -> ai.deleteWorldbook(target.id)
                        }
                        if (deleted) onDismiss()
                    },
                    modifier = Modifier.testTag("role-delete-confirm"),
                ) {
                    Text("删除")
                }
            }
        }
    }
}
