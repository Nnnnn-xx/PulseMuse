package com.pulsemuse.android.ui

import android.os.Build
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.pulsemuse.android.ControlUiState
import com.pulsemuse.android.DeviceController
import com.pulsemuse.android.DeviceHudTable
import com.pulsemuse.android.MemoryColumn
import com.pulsemuse.android.MemoryRow
import com.pulsemuse.android.WaveProgress
import com.pulsemuse.android.WaveStepSpec
import kotlinx.coroutines.delay
import kotlin.math.roundToInt
import kotlin.math.sin

class WaveHistory {
    val samples = mutableStateListOf<Float>()
}

@Composable
fun RecordWaveHistory(
    active: Boolean,
    strength: Float,
    history: WaveHistory,
) {
    val latestStrength by rememberUpdatedState(strength.coerceIn(0f, 1f))
    LaunchedEffect(active, history) {
        if (!active || Build.FINGERPRINT.contains("robolectric", ignoreCase = true)) {
            history.samples.clear()
            return@LaunchedEffect
        }
        while (true) {
            history.samples.add(latestStrength)
            while (history.samples.size > 300) history.samples.removeAt(0)
            delay(100)
        }
    }
}

data class DeviceHudView(
    val active: Boolean,
    val strength: Int,
    val countdown: String,
    val mode: String,
    val loop: String,
    val durationText: String,
)

fun deriveDeviceHudView(state: ControlUiState): DeviceHudView {
    if (state.soundOn) {
        val level = (state.soundLevel * 2).coerceIn(0, 100)
        val active = state.soundRunning || state.soundLevel > 0
        return DeviceHudView(
            active = active,
            strength = level,
            countdown = if (active) "∞" else "--",
            mode = "声音共鸣",
            loop = "关",
            durationText = if (active) "持续" else "--",
        )
    }
    if (state.wave.active) {
        val strength = state.wave.strength.roundToInt().coerceIn(0, 100)
        val duration = if (state.wave.looping) {
            "${state.wave.elapsed.toInt()}/∞"
        } else {
            "${state.wave.elapsed.toInt()}/${state.wave.duration.roundToInt()} 秒"
        }
        return DeviceHudView(
            active = true,
            strength = strength,
            countdown = duration,
            mode = "波形",
            loop = if (state.wave.looping) "开" else "关",
            durationText = duration,
        )
    }
    val active = state.running == true && state.intensity > 0
    return DeviceHudView(
        active = active,
        strength = state.intensity.coerceIn(0, 100),
        countdown = if (active) "∞" else "--",
        mode = if (active) "手动" else "待机",
        loop = "关",
        durationText = if (active) "持续" else "--",
    )
}

fun orderedHudTables(tables: List<DeviceHudTable>): List<DeviceHudTable> {
    val global = tables.filter { it.summary.id == "global_data" }
    return global + tables.filter { it.summary.id != "global_data" }
}

fun memoryFieldEntries(columns: List<MemoryColumn>, row: MemoryRow): List<Pair<String, String>> {
    val entries = mutableListOf<Pair<String, String>>()
    val seen = mutableSetOf<String>()
    for (column in columns) {
        val value = row.fields[column.name].orEmpty()
        if (value.isNotBlank()) {
            entries += column.name to value
            seen += column.name
        }
    }
    for ((key, value) in row.fields) {
        if (key in seen || value.isBlank()) continue
        entries += key to value
    }
    return entries
}

private fun globalDataRow(tables: List<DeviceHudTable>): MemoryRow? =
    (tables.firstOrNull { it.summary.id == "global_data" } ?: tables.firstOrNull())
        ?.rows
        ?.firstOrNull()

@Composable
fun MiniDeviceStatusBar(
    controller: DeviceController,
    tables: List<DeviceHudTable>,
    history: WaveHistory,
    onClick: () -> Unit,
    heartbeatOn: Boolean = false,
    heartbeatLevel: Int = 25,
    heartbeatError: String? = null,
    onToggleHeartbeat: () -> Unit = {},
) {
    val device = controller.state
    val view = deriveDeviceHudView(device)
    val globalRow = globalDataRow(tables)
    val location = globalRow?.fields?.get("当前详细地点").orEmpty().ifBlank { "--" }
    val time = globalRow?.fields?.get("当前时间").orEmpty().ifBlank { "--" }

    Surface(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .testTag("device-status-mini"),
        shape = RoundedCornerShape(topStart = 12.dp, topEnd = 12.dp),
        color = Color.Transparent,
        tonalElevation = 0.dp,
    ) {
        Column(
            modifier = Modifier
                .padding(horizontal = 12.dp, vertical = 6.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                DeviceWaveform(
                    wave = device.wave,
                    steps = device.waveSteps,
                    strength = view.strength / 100.0,
                    active = view.active,
                    showGrid = true,
                    showFrame = true,
                    dynamic = true,
                    history = history,
                    modifier = Modifier
                        .weight(0.34f)
                        .height(26.dp)
                        .testTag("device-status-waveform"),
                )
                Column(modifier = Modifier.weight(0.66f)) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Text(
                                "强度",
                                style = MaterialTheme.typography.labelMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            Text(
                                "${view.strength}",
                                style = MaterialTheme.typography.titleLarge,
                                fontWeight = FontWeight.SemiBold,
                                modifier = Modifier.testTag("device-status-intensity"),
                            )
                        }
                        if (view.countdown != "--" && view.countdown.isNotBlank()) {
                            Text(
                                view.countdown,
                                style = MaterialTheme.typography.titleSmall,
                                fontWeight = FontWeight.SemiBold,
                                modifier = Modifier.testTag("device-status-countdown"),
                            )
                        }
                    }
                    Text(
                        "${view.mode} · 循环 ${view.loop}",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.testTag("device-status-mode"),
                    )
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        "地点 $location",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.fillMaxWidth().testTag("device-status-location"),
                    )
                    Text(
                        "时间 $time",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.fillMaxWidth().testTag("device-status-time"),
                    )
                }
                val pillError = heartbeatError ?: if (heartbeatOn && !device.connected) "未连接设备" else null
                val pillColor = if (pillError != null) {
                    MaterialTheme.colorScheme.error
                } else if (heartbeatOn) {
                    MaterialTheme.colorScheme.primary
                } else {
                    MaterialTheme.colorScheme.onSurfaceVariant
                }
                Surface(
                    modifier = Modifier
                        .clickable(onClick = onToggleHeartbeat)
                        .testTag("heartbeat-btn"),
                    shape = RoundedCornerShape(8.dp),
                    color = pillColor.copy(alpha = if (heartbeatOn) 0.14f else 0.06f),
                    border = BorderStroke(1.dp, pillColor.copy(alpha = if (heartbeatOn) 0.45f else 0.22f)),
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(5.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .size(6.dp)
                                .background(pillColor, CircleShape),
                        )
                        Text(
                            pillError?.let { "未连接" } ?: if (heartbeatOn) "心跳 $heartbeatLevel" else "心跳",
                            style = MaterialTheme.typography.labelSmall,
                            color = pillColor,
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun FullDeviceStatusBar(
    controller: DeviceController,
    tables: List<DeviceHudTable>,
    history: WaveHistory,
    onCollapse: () -> Unit,
    modifier: Modifier = Modifier,
    onStop: () -> Unit = { controller.stop() },
) {
    val device = controller.state
    val view = deriveDeviceHudView(device)
    var expandedTables by remember { mutableStateOf(setOf<String>()) }

    Surface(
        modifier = modifier.fillMaxWidth(),
        shape = RoundedCornerShape(topStart = 16.dp, topEnd = 16.dp),
        color = MaterialTheme.colorScheme.surface,
        tonalElevation = 0.dp,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(max = 380.dp)
                .verticalScroll(rememberScrollState())
                .padding(12.dp)
                .testTag("device-status-full"),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    "设备状态",
                    style = MaterialTheme.typography.titleMedium,
                    modifier = Modifier.weight(1f),
                )
                Button(
                    onClick = onStop,
                    enabled = view.active,
                    modifier = Modifier.testTag("device-status-stop"),
                ) {
                    Text("停止")
                }
                TextButton(
                    onClick = onCollapse,
                    modifier = Modifier.testTag("device-status-collapse"),
                ) {
                    Text("收起")
                }
            }

            Text(
                "震动",
                style = MaterialTheme.typography.titleSmall,
                modifier = Modifier.testTag("device-status-section-vibration"),
            )
            DeviceWaveform(
                wave = device.wave,
                steps = device.waveSteps,
                strength = view.strength / 100.0,
                active = view.active,
                dynamic = true,
                history = history,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(64.dp)
                    .testTag("device-status-full-waveform"),
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text("强度 ${view.strength} / 100", style = MaterialTheme.typography.bodySmall)
                Text("倒计时 ${view.countdown}", style = MaterialTheme.typography.bodySmall)
                Text("模式 ${view.mode}", style = MaterialTheme.typography.bodySmall)
                Text("循环 ${view.loop}", style = MaterialTheme.typography.bodySmall)
            }
            HorizontalDivider()

            Text(
                "记忆表",
                style = MaterialTheme.typography.titleSmall,
                modifier = Modifier.testTag("device-status-section-memory"),
            )
            if (tables.isEmpty()) {
                Text("当前会话暂无记忆表", style = MaterialTheme.typography.bodySmall)
            } else {
                orderedHudTables(tables).forEach { table ->
                    val expanded = table.summary.id in expandedTables
                    Surface(
                        modifier = Modifier
                            .fillMaxWidth()
                            .testTag("device-status-table-${table.summary.id}"),
                        shape = RoundedCornerShape(12.dp),
                        color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.35f),
                        border = BorderStroke(
                            1.dp,
                            MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.55f),
                        ),
                    ) {
                        Column(
                            modifier = Modifier.padding(10.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable {
                                        expandedTables = if (expanded) {
                                            expandedTables - table.summary.id
                                        } else {
                                            expandedTables + table.summary.id
                                        }
                                    }
                                    .padding(vertical = 2.dp)
                                    .testTag("device-status-table-toggle-${table.summary.id}"),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                Text(
                                    if (expanded) "▾" else "▸",
                                    style = MaterialTheme.typography.labelMedium,
                                    color = MaterialTheme.colorScheme.primary,
                                )
                                Text(
                                    table.summary.name,
                                    style = MaterialTheme.typography.titleSmall,
                                    modifier = Modifier.weight(1f),
                                )
                                Surface(
                                    shape = RoundedCornerShape(999.dp),
                                    color = MaterialTheme.colorScheme.primary.copy(alpha = 0.12f),
                                ) {
                                    Text(
                                        "${table.rows.size} 行",
                                        style = MaterialTheme.typography.labelSmall,
                                        color = MaterialTheme.colorScheme.primary,
                                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
                                    )
                                }
                            }
                            if (expanded) {
                                if (table.rows.isEmpty()) {
                                    Text(
                                        "这张表还没有数据",
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                } else {
                                    table.rows.forEach { row ->
                                        val entries = memoryFieldEntries(table.summary.columns, row)
                                        Surface(
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .testTag("device-status-row-${table.summary.id}-${row.rowId}"),
                                            shape = RoundedCornerShape(10.dp),
                                            color = MaterialTheme.colorScheme.surface,
                                            border = BorderStroke(
                                                1.dp,
                                                MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.45f),
                                            ),
                                        ) {
                                            Column(
                                                modifier = Modifier.padding(10.dp),
                                                verticalArrangement = Arrangement.spacedBy(6.dp),
                                            ) {
                                                if (entries.isEmpty()) {
                                                    Text("（空行）", style = MaterialTheme.typography.bodySmall)
                                                } else {
                                                    entries.chunked(2).forEach { pair ->
                                                        Row(
                                                            modifier = Modifier.fillMaxWidth(),
                                                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                                                        ) {
                                                            pair.forEach { (name, value) ->
                                                                Column(
                                                                    modifier = Modifier
                                                                        .weight(1f)
                                                                        .testTag(
                                                                            "device-status-field-${table.summary.id}-${row.rowId}-$name",
                                                                        ),
                                                                    verticalArrangement = Arrangement.spacedBy(2.dp),
                                                                ) {
                                                                    Text(
                                                                        name,
                                                                        style = MaterialTheme.typography.labelSmall,
                                                                        color = MaterialTheme.colorScheme.primary,
                                                                        fontWeight = FontWeight.SemiBold,
                                                                    )
                                                                    Text(
                                                                        value,
                                                                        style = MaterialTheme.typography.bodySmall,
                                                                        color = MaterialTheme.colorScheme.onSurface,
                                                                    )
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun DeviceWaveform(
    wave: WaveProgress,
    steps: List<WaveStepSpec>,
    strength: Double,
    active: Boolean,
    showGrid: Boolean = true,
    showFrame: Boolean = false,
    dynamic: Boolean = false,
    history: WaveHistory? = null,
    modifier: Modifier = Modifier,
) {
    val dark = MaterialTheme.colorScheme.surface.luminance() < 0.5f
    val lineColor = if (active) {
        if (dark) Color(0xFF60A5FA) else Color(0xFF1D4ED8)
    } else {
        MaterialTheme.colorScheme.outline
    }
    val gridColor = if (dark) {
        Color(0xFF93C5FD).copy(alpha = 0.28f)
    } else {
        Color(0xFF93C5FD).copy(alpha = 0.55f)
    }

    Canvas(modifier = modifier) {
        val width = size.width
        val height = size.height
        if (width <= 0f || height <= 0f) return@Canvas
        if (showFrame) {
            val corner = CornerRadius(8.dp.toPx(), 8.dp.toPx())
            drawRoundRect(
                color = lineColor.copy(alpha = 0.04f),
                cornerRadius = corner,
            )
            drawRoundRect(
                color = lineColor.copy(alpha = 0.16f),
                cornerRadius = corner,
                style = Stroke(width = 1f),
            )
        }
        if (showGrid) {
            for (i in 1..4) {
                val y = height * i / 5f
                drawLine(gridColor, Offset(0f, y), Offset(width, y), strokeWidth = 1f)
            }
            for (i in 1..5) {
                val x = width * i / 6f
                drawLine(gridColor, Offset(x, 0f), Offset(x, height), strokeWidth = 1f)
            }
        }
        val points = waveformPoints(
            width,
            height,
            wave,
            steps,
            strength,
            active,
            history?.samples ?: emptyList(),
            dynamic,
        )
        if (points.isEmpty() || !active) return@Canvas
        val line = Path()
        val fill = Path()
        line.moveTo(points.first().x, points.first().y)
        fill.moveTo(points.first().x, height)
        fill.lineTo(points.first().x, points.first().y)
        points.drop(1).forEach { point ->
            line.lineTo(point.x, point.y)
            fill.lineTo(point.x, point.y)
        }
        fill.lineTo(points.last().x, height)
        fill.close()
        drawPath(
            fill,
            brush = Brush.verticalGradient(
                colors = listOf(lineColor.copy(alpha = 0.24f), Color.Transparent),
                startY = 0f,
                endY = height,
            ),
        )
        drawPath(line, lineColor, style = Stroke(width = 2.5f))
        drawCircle(lineColor, radius = 3f, center = points.last())
    }
}

internal fun waveformPoints(
    width: Float,
    height: Float,
    wave: WaveProgress,
    steps: List<WaveStepSpec>,
    strength: Double,
    active: Boolean,
    history: List<Float> = emptyList(),
    dynamic: Boolean = false,
): List<Offset> {
    val count = 48
    val values = when {
        !active -> List(count + 1) { 0.0 }
        dynamic -> {
            val window = 300
            val offset = window - history.size
            val phase = (System.nanoTime() / 1_000_000_000.0) * 6.0
            (0..count).map { i ->
                val windowIndex = (i / count.toDouble() * (window - 1)).roundToInt()
                val historyIndex = windowIndex - offset
                val base = if (historyIndex in history.indices) history[historyIndex].toDouble() else 0.0
                val oscillation = sin(phase + windowIndex * 0.05) * (0.02 + 0.04 * base)
                (base + oscillation).coerceIn(0.0, 1.0)
            }
        }
        steps.isNotEmpty() -> {
            val total = steps.sumOf { it.seconds }.coerceAtLeast(0.001)
            val progress = if (wave.active && wave.duration > 0) {
                (wave.elapsed / wave.duration).coerceIn(0.0, 1.0)
            } else {
                1.0
            }
            (0..count).map { i ->
                val t = total * i / count
                var accumulated = 0.0
                var value = steps.last().strength / 100.0
                for (step in steps) {
                    accumulated += step.seconds
                    if (t <= accumulated) {
                        value = step.strength / 100.0
                        break
                    }
                }
                val played = if (i / count.toDouble() <= progress) value else 0.0
                played.coerceIn(0.0, 1.0)
            }
        }
        else -> {
            val base = strength.coerceIn(0.0, 1.0)
            (0..count).map { i ->
                val phase = i / count.toDouble() * Math.PI * 4
                (base * (0.65 + 0.35 * sin(phase))).coerceIn(0.0, 1.0)
            }
        }
    }
    return values.mapIndexed { i, value ->
        val x = width * i / count
        val y = height - (value * height * 0.84).toFloat() - height * 0.08f
        Offset(x, y)
    }
}
