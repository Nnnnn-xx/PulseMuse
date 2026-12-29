package com.pulsemuse.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.pulsemuse.android.AiState
import com.pulsemuse.android.AppState
import com.pulsemuse.android.MemoryColumn
import com.pulsemuse.android.MemoryRow
import com.pulsemuse.android.MemoryTableDetail
import kotlinx.coroutines.launch

private val INJECTION_MODES = listOf(
    "full" to "完整注入",
    "index_keyword" to "索引关键词",
    "tool_only" to "仅工具",
)

@Composable
fun MemoryScreen(state: AppState, onBack: () -> Unit) {
    val ai = state.ai
    val scope = rememberCoroutineScope()

    LaunchedEffect(ai.activeSessionId, ai.memoryRevision) {
        if (ai.activeSessionId != null) ai.loadMemoryTables()
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize().padding(16.dp).testTag("screen-memory"),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            Row(verticalAlignment = Alignment.CenterVertically) {
                TextButton(
                    onClick = onBack,
                    modifier = Modifier.testTag("memory-back"),
                ) { Text("返回") }
                Text(
                    "记忆表",
                    style = MaterialTheme.typography.titleLarge,
                    modifier = Modifier.weight(1f),
                )
                TextButton(
                    onClick = { ai.refreshMemory() },
                    modifier = Modifier.testTag("memory-refresh"),
                ) { Text("刷新") }
            }
        }

        if (ai.activeSessionId == null) {
            item {
                Text("请先创建或选择会话", style = MaterialTheme.typography.bodyMedium)
            }
        } else {
            ai.memorySchedule?.let { schedule ->
                item {
                    Text(
                        "已整理 ${schedule.processedLayers} / ${schedule.totalLayers} 层 · 间隔 ${schedule.autoIntervalLayers} 层 · 参考 ${schedule.autoRefLayers} 层",
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.testTag("memory-schedule-state"),
                    )
                }
            }
            item {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Button(
                        onClick = { scope.launch { ai.updateMemoryNow() } },
                        enabled = !ai.memoryUpdating,
                        modifier = Modifier.testTag("memory-update-now"),
                    ) { Text(if (ai.memoryUpdating) "整理中…" else "立即整理") }
                    if (ai.memorySchedule?.pending == true) {
                        TextButton(
                            onClick = { scope.launch { ai.skipPendingMemoryUpdate() } },
                            modifier = Modifier.testTag("memory-skip-update"),
                        ) { Text("跳过待整理") }
                    }
                }
            }
            ai.memoryStatus?.let { status ->
                item {
                    Text(
                        status,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.testTag("memory-status"),
                    )
                }
            }
            ai.memoryError?.let { error ->
                item {
                    Text(
                        error,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.testTag("memory-error"),
                    )
                }
            }
            item {
                LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(ai.memoryTables, key = { it.id }) { table ->
                        FilterChip(
                            selected = ai.selectedMemoryTableId == table.id,
                            onClick = { ai.selectMemoryTable(table.id) },
                            label = { Text("${table.name} ${table.rowCount}") },
                            modifier = Modifier.testTag("memory-table-${table.id}"),
                        )
                    }
                }
            }

            val detail = ai.memoryTableDetail
            if (detail == null) {
                item {
                    Text("当前会话暂无记忆表", style = MaterialTheme.typography.bodySmall)
                }
            } else {
                item {
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(
                            detail.name,
                            style = MaterialTheme.typography.titleMedium,
                            modifier = Modifier.testTag("memory-table-name"),
                        )
                        Text("${ai.memoryRows.size} 行", style = MaterialTheme.typography.bodySmall)
                        InjectionModeRow(ai, detail)
                    }
                }
                if (ai.memoryRows.isEmpty()) {
                    item {
                        Text("这张表还没有数据", style = MaterialTheme.typography.bodySmall)
                    }
                }
                items(ai.memoryRows, key = { it.rowId }) { row ->
                    MemoryRowEditor(
                        row = row,
                        columns = detail.columns,
                        onSave = { values -> ai.saveMemoryRow(row.rowId, values) },
                        onDelete = { ai.deleteMemoryRow(row.rowId) },
                    )
                }
                item {
                    var adding by remember(detail.id) { mutableStateOf(false) }
                    if (adding) {
                        MemoryDraftEditor(
                            columns = detail.columns,
                            onSave = { values ->
                                if (ai.addMemoryRow(values)) adding = false
                            },
                            onCancel = { adding = false },
                        )
                    } else {
                        Button(
                            onClick = { adding = true },
                            enabled = !(detail.singleRow && ai.memoryRows.isNotEmpty()),
                            modifier = Modifier.testTag("memory-add-row"),
                        ) { Text("新增行") }
                    }
                }
            }
        }
    }
}

@Composable
private fun InjectionModeRow(ai: AiState, detail: MemoryTableDetail) {
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        INJECTION_MODES.forEach { (mode, label) ->
            FilterChip(
                selected = detail.injectionMode == mode,
                onClick = { ai.setMemoryInjectionMode(mode) },
                label = { Text(label) },
                modifier = Modifier.testTag("memory-injection-$mode"),
            )
        }
    }
}

@Composable
private fun MemoryRowEditor(
    row: MemoryRow,
    columns: List<MemoryColumn>,
    onSave: (Map<String, String>) -> Boolean,
    onDelete: () -> Unit,
) {
    var values by remember(row.rowId, row.fields) {
        mutableStateOf(columns.associate { it.name to (row.fields[it.name] ?: "") })
    }
    Card(modifier = Modifier.fillMaxWidth().testTag("memory-row-${row.rowId}")) {
        Column(
            modifier = Modifier.padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            columns.forEach { column ->
                OutlinedTextField(
                    value = values[column.name].orEmpty(),
                    onValueChange = { values = values + (column.name to it) },
                    label = { Text(column.name) },
                    modifier = Modifier
                        .fillMaxWidth()
                        .testTag("memory-field-${row.rowId}-${column.name}"),
                    maxLines = if (column.type == "text") 4 else 1,
                )
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(
                    onClick = { onSave(values) },
                    modifier = Modifier.testTag("memory-save-${row.rowId}"),
                ) { Text("保存") }
                TextButton(
                    onClick = onDelete,
                    modifier = Modifier.testTag("memory-delete-${row.rowId}"),
                ) { Text("删除") }
            }
        }
    }
}

@Composable
private fun MemoryDraftEditor(
    columns: List<MemoryColumn>,
    onSave: (Map<String, String>) -> Unit,
    onCancel: () -> Unit,
) {
    var values by remember(columns) {
        mutableStateOf(columns.associate { it.name to it.defaultValue })
    }
    Card(modifier = Modifier.fillMaxWidth().testTag("memory-draft-row")) {
        Column(
            modifier = Modifier.padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            columns.forEach { column ->
                OutlinedTextField(
                    value = values[column.name].orEmpty(),
                    onValueChange = { values = values + (column.name to it) },
                    label = { Text(column.name) },
                    modifier = Modifier
                        .fillMaxWidth()
                        .testTag("memory-draft-field-${column.name}"),
                    maxLines = if (column.type == "text") 4 else 1,
                )
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(
                    onClick = { onSave(values) },
                    modifier = Modifier.testTag("memory-draft-save"),
                ) { Text("保存") }
                TextButton(
                    onClick = onCancel,
                    modifier = Modifier.testTag("memory-draft-cancel"),
                ) { Text("取消") }
            }
        }
    }
}
