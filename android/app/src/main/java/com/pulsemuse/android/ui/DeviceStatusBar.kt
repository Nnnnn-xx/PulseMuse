package com.pulsemuse.android.ui

import android.os.Build
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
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
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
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
import kotlin.math.roundToInt
import kotlin.math.sin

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
    onClick: () -> Unit,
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
                    showGrid = false,
                    dynamic = true,
                    modifier = Modifier
                        .weight(0.5f)
                        .height(24.dp)
                        .testTag("device-status-waveform"),
                )
                Row(
                    modifier = Modifier.weight(0.5f),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.End,
                ) {
                    Text(
                        "强度",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Text(
                        "${view.strength}",
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.testTag("device-status-intensity"),
                    )
                    Text(
                        view.countdown,
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.testTag("device-status-countdown"),
                    )
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(
                    view.mode,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.primary,
                    modifier = Modifier
                        .background(
                            MaterialTheme.colorScheme.primary.copy(alpha = 0.10f),
                            RoundedCornerShape(6.dp),
                        )
                        .padding(horizontal = 6.dp, vertical = 2.dp)
                        .testTag("device-status-mode"),
                )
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
            }
        }
    }
}

@Composable
fun FullDeviceStatusBar(
    controller: DeviceController,
    tables: List<DeviceHudTable>,
    onCollapse: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val device = controller.state
    val view = deriveDeviceHudView(device)

    Surface(
        modifier = modifier.fillMaxWidth(),
        shape = RoundedCornerShape(topStart = 16.dp, topEnd = 16.dp),
        color = Color.Transparent,
        tonalElevation = 0.dp,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .background(
                    Brush.verticalGradient(
                        listOf(
                            MaterialTheme.colorScheme.surface,
                            MaterialTheme.colorScheme.primary.copy(alpha = 0.08f),
                        )
                    )
                )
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
                    onClick = { controller.stop() },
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
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .testTag("device-status-table-${table.summary.id}"),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Text(
                            table.summary.name,
                            style = MaterialTheme.typography.titleSmall,
                        )
                        if (table.rows.isEmpty()) {
                            Text(
                                "这张表还没有数据",
                                style = MaterialTheme.typography.bodySmall,
                            )
                        } else {
                            table.rows.forEach { row ->
                                val entries = memoryFieldEntries(table.summary.columns, row)
                                Column(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .testTag("device-status-row-${table.summary.id}-${row.rowId}"),
                                    verticalArrangement = Arrangement.spacedBy(2.dp),
                                ) {
                                    if (entries.isEmpty()) {
                                        Text("（空行）", style = MaterialTheme.typography.bodySmall)
                                    } else {
                                        entries.forEach { (name, value) ->
                                            Text(
                                                "$name：$value",
                                                style = MaterialTheme.typography.bodySmall,
                                                modifier = Modifier
                                                    .fillMaxWidth()
                                                    .testTag(
                                                        "device-status-field-${table.summary.id}-${row.rowId}-$name",
                                                    ),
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

@Composable
private fun DeviceWaveform(
    wave: WaveProgress,
    steps: List<WaveStepSpec>,
    strength: Double,
    active: Boolean,
    showGrid: Boolean = true,
    dynamic: Boolean = false,
    modifier: Modifier = Modifier,
) {
    var phase by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(active, dynamic) {
        if (!active || !dynamic || Build.FINGERPRINT.contains("robolectric", ignoreCase = true)) {
            phase = 0f
            return@LaunchedEffect
        }
        val start = withFrameNanos { it }
        while (true) {
            withFrameNanos { now ->
                phase = ((now - start) / 1_000_000_000f) % 1f
            }
        }
    }
    val lineColor = if (active) {
        MaterialTheme.colorScheme.primary
    } else {
        MaterialTheme.colorScheme.outline
    }
    val fillColor = lineColor.copy(alpha = 0.16f)
    val gridColor = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f)

    Canvas(modifier = modifier) {
        val width = size.width
        val height = size.height
        if (width <= 0f || height <= 0f) return@Canvas
        if (showGrid) {
            for (i in 1..3) {
                val y = height * i / 4f
                drawLine(gridColor, Offset(0f, y), Offset(width, y), strokeWidth = 1f)
            }
        }
        val points = waveformPoints(width, height, wave, steps, strength, active, phase, dynamic)
        if (points.isEmpty()) return@Canvas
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
        drawPath(fill, fillColor)
        drawPath(line, lineColor, style = Stroke(width = 2.5f))
    }
}

internal fun waveformPoints(
    width: Float,
    height: Float,
    wave: WaveProgress,
    steps: List<WaveStepSpec>,
    strength: Double,
    active: Boolean,
    phase: Float = 0f,
    dynamic: Boolean = false,
): List<Offset> {
    val count = 48
    val values = when {
        !active -> List(count + 1) { 0.0 }
        dynamic -> {
            val base = strength.coerceIn(0.0, 1.0)
            val shift = phase * 2.0 * Math.PI
            (0..count).map { i ->
                val x = i / count.toDouble()
                val waveValue = 0.6 + 0.4 * sin(x * Math.PI * 4.0 + shift)
                (base * waveValue).coerceIn(0.0, 1.0)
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
