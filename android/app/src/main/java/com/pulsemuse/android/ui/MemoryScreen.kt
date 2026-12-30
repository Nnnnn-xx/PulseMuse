package com.pulsemuse.android.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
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
import androidx.compose.ui.text.font.FontWeight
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
    val colors = pulseColors

    LaunchedEffect(ai.activeSessionId, ai.memoryRevision) {
        if (ai.activeSessionId != null) ai.loadMemoryTables()
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize().padding(16.dp).testTag("screen-memory"),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Surface(
                    onClick = onBack,
                    shape = RoundedCornerShape(999.dp),
                    color = colors.surface2,
                    border = BorderStroke(1.dp, colors.border),
                    modifier = Modifier.testTag("memory-back"),
                ) {
                    Text(
                        "‹ 返回",
                        style = MaterialTheme.typography.labelMedium,
                        color = colors.fg,
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 7.dp),
                    )
                }
                Text(
                    "记忆表",
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.weight(1f).padding(horizontal = 12.dp),
                )
                Surface(
                    onClick = { ai.refreshMemory() },
                    shape = RoundedCornerShape(999.dp),
                    color = colors.surface2,
                    border = BorderStroke(1.dp, colors.border),
                    modifier = Modifier.testTag("memory-refresh"),
                ) {
                    Text(
                        "刷新",
                        style = MaterialTheme.typography.labelMedium,
                        color = colors.fg,
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 7.dp),
                    )
                }
            }
        }

        if (ai.activeSessionId == null) {
            item {
                PulseCard(modifier = Modifier.fillMaxWidth()) {
                    Text(
                        "请先创建或选择会话",
                        style = MaterialTheme.typography.bodyMedium,
                        color = colors.muted,
                        modifier = Modifier.padding(16.dp),
                    )
                }
            }
        } else {
            ai.memorySchedule?.let { schedule ->
                item {
                    val fraction = if (schedule.totalLayers > 0) {
                        (schedule.processedLayers.toFloat() / schedule.totalLayers)
                            .coerceIn(0f, 1f)
                    } else {
                        0f
                    }
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                "已整理 ${schedule.processedLayers} / ${schedule.totalLayers} 层 · 间隔 ${schedule.autoIntervalLayers} 层 · 参考 ${schedule.autoRefLayers} 层",
                                style = MaterialTheme.typography.labelSmall,
                                color = colors.muted,
                                modifier = Modifier
                                    .weight(1f)
                                    .testTag("memory-schedule-state"),
                            )
                            Text(
                                "每 ${schedule.autoIntervalLayers} 层整理",
                                style = MaterialTheme.typography.labelSmall,
                                color = colors.accent,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(4.dp)
                                .background(colors.track, RoundedCornerShape(999.dp)),
                        ) {
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth(fraction)
                                    .height(4.dp)
                                    .background(colors.accent, RoundedCornerShape(999.dp)),
                            )
                        }
                    }
                }
            }
            item {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    PulseButton(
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
                        color = colors.muted,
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
                        val selected = ai.selectedMemoryTableId == table.id
                        Surface(
                            onClick = { ai.selectMemoryTable(table.id) },
                            shape = RoundedCornerShape(999.dp),
                            color = if (selected) colors.accent else colors.surface2,
                            border = BorderStroke(
                                1.dp,
                                if (selected) colors.accent else colors.border,
                            ),
                            modifier = Modifier.testTag("memory-table-${table.id}"),
                        ) {
                            Text(
                                "${table.name} ${table.rowCount}",
                                style = MaterialTheme.typography.labelMedium,
                                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                                color = if (selected) colors.onAccent else colors.fg,
                                modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
                            )
                        }
                    }
                }
            }

            val detail = ai.memoryTableDetail
            if (detail == null) {
                item {
                    Text(
                        "当前会话暂无记忆表",
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.muted,
                    )
                }
            } else {
                item {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Row(verticalAlignment = Alignment.Bottom) {
                            Text(
                                detail.name,
                                style = MaterialTheme.typography.titleMedium,
                                fontWeight = FontWeight.SemiBold,
                                modifier = Modifier
                                    .weight(1f)
                                    .testTag("memory-table-name"),
                            )
                            Text(
                                "${ai.memoryRows.size} 行",
                                style = MaterialTheme.typography.labelSmall,
                                color = colors.muted,
                            )
                        }
                        InjectionModeRow(ai, detail)
                    }
                }
                if (ai.memoryRows.isEmpty()) {
                    item {
                        Text(
                            "这张表还没有数据",
                            style = MaterialTheme.typography.bodySmall,
                            color = colors.muted,
                        )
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
                        PulseOutlinedButton(
                            onClick = { adding = true },
                            enabled = !(detail.singleRow && ai.memoryRows.isNotEmpty()),
                            modifier = Modifier
                                .fillMaxWidth()
                                .testTag("memory-add-row"),
                        ) { Text("新增行") }
                    }
                }
            }
        }
    }
}

@Composable
private fun InfoChip(text: String) {
    val colors = pulseColors
    Surface(
        shape = RoundedCornerShape(999.dp),
        color = colors.surface2,
        border = BorderStroke(1.dp, colors.border),
    ) {
        Text(
            text,
            style = MaterialTheme.typography.labelSmall,
            color = colors.muted,
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
        )
    }
}

@Composable
private fun InjectionModeRow(ai: AiState, detail: MemoryTableDetail) {
    val colors = pulseColors
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        INJECTION_MODES.forEach { (mode, label) ->
            val selected = detail.injectionMode == mode
            Surface(
                onClick = { ai.setMemoryInjectionMode(mode) },
                shape = RoundedCornerShape(999.dp),
                color = if (selected) colors.accentSoft else colors.surface2,
                border = BorderStroke(
                    1.dp,
                    if (selected) colors.accentBorder else colors.border,
                ),
                modifier = Modifier.testTag("memory-injection-$mode"),
            ) {
                Text(
                    label,
                    style = MaterialTheme.typography.labelSmall,
                    fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                    color = if (selected) colors.accent else colors.muted,
                    modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                )
            }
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
    val colors = pulseColors
    var values by remember(row.rowId, row.fields) {
        mutableStateOf(columns.associate { it.name to (row.fields[it.name] ?: "") })
    }
    PulseCard(modifier = Modifier.fillMaxWidth().testTag("memory-row-${row.rowId}")) {
        Column(
            modifier = Modifier.padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    "第 ${row.rowId} 行",
                    style = MaterialTheme.typography.labelMedium,
                    color = colors.accent,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.weight(1f),
                )
                TextButton(
                    onClick = onDelete,
                    modifier = Modifier.testTag("memory-delete-${row.rowId}"),
                ) { Text("删除", color = MaterialTheme.colorScheme.error) }
            }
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
            PulseButton(
                onClick = { onSave(values) },
                modifier = Modifier.testTag("memory-save-${row.rowId}"),
            ) { Text("保存") }
        }
    }
}

@Composable
private fun MemoryDraftEditor(
    columns: List<MemoryColumn>,
    onSave: (Map<String, String>) -> Unit,
    onCancel: () -> Unit,
) {
    val colors = pulseColors
    var values by remember(columns) {
        mutableStateOf(columns.associate { it.name to it.defaultValue })
    }
    PulseCard(modifier = Modifier.fillMaxWidth().testTag("memory-draft-row")) {
        Column(
            modifier = Modifier.padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                "新增一行",
                style = MaterialTheme.typography.labelMedium,
                color = colors.accent,
                fontWeight = FontWeight.SemiBold,
            )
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
                PulseButton(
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
