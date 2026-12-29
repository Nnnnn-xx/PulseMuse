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
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.pulsemuse.android.AiState

enum class RoleLibraryTab(val label: String, val key: String, val testTag: String) {
    PERSONA("人设卡", "persona", "role-tab-persona"),
    USER_CARD("主角卡", "user-card", "role-tab-user-card"),
    WORLDBOOK("世界书", "worldbook", "role-tab-worldbook"),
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
            else -> {
                Button(
                    onClick = { editor = CardEditorTarget(tab, null, "", "", "") },
                    modifier = Modifier.padding(top = 8.dp).testTag("role-add"),
                ) {
                    Text("新增${tab.label}")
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
