package com.pulsemuse.android.ui

import android.os.Build
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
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
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.pulsemuse.android.ControlUiState
import com.pulsemuse.android.DeviceController
import com.pulsemuse.android.DeviceHudTable
import com.pulsemuse.android.MemoryColumn
import com.pulsemuse.android.MemoryRow
import com.pulsemuse.android.WaveProgress
import com.pulsemuse.android.WaveStepSpec
import kotlinx.coroutines.delay
import kotlin.math.ceil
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
    val title: String,
    val summary: String,
)

fun presetModeLabel(mode: Int?): String =
    if (mode != null && mode in 1..10) "模式 $mode" else "待机"

fun currentControlModeLabel(state: ControlUiState, dragRunning: Boolean = false): String {
    if (state.soundOn) return "共鸣"
    if (state.wave.active) return "序列"
    if (dragRunning) return "指滑"
    if (state.running == true) {
        val mode = state.mode
        return if (mode != null && mode in 1..10) presetModeLabel(mode) else "恒定"
    }
    return "待机"
}

fun deriveDeviceHudView(state: ControlUiState, dragRunning: Boolean = false): DeviceHudView {
    if (state.soundOn) {
        val level = (state.soundLevel * 2).coerceIn(0, 100)
        val active = state.soundRunning || state.soundLevel > 0
        return DeviceHudView(
            active = active,
            strength = level,
            countdown = if (active) "∞" else "--",
            mode = "共鸣",
            loop = "关",
            durationText = if (active) "持续" else "--",
            title = if (active) "声音共鸣中" else "声音共鸣",
            summary = if (active) "按系统音量实时输出 · 强度 $level / 100" else "已开启，等待音频",
        )
    }
    if (state.wave.active) {
        val strength = state.wave.strength.roundToInt().coerceIn(0, 100)
        val duration = if (state.wave.looping) {
            "${state.wave.elapsed.toInt()}/∞"
        } else {
            "${state.wave.elapsed.toInt()}/${state.wave.duration.roundToInt()} 秒"
        }
        val remaining = ceil(state.wave.remaining).toInt().coerceAtLeast(0)
        val summary = buildString {
            append("第 ${state.wave.index}/${state.wave.total} 步 · 强度 $strength% · 剩余 $remaining 秒")
            if (state.wave.looping) append(" · 循环")
        }
        val title = when {
            state.aiControlled -> "AI 控制中"
            state.interfaceControlled -> "接口控制中"
            else -> "波形播放中"
        }
        return DeviceHudView(
            active = true,
            strength = strength,
            countdown = duration,
            mode = "序列",
            loop = if (state.wave.looping) "开" else "关",
            durationText = duration,
            title = title,
            summary = summary,
        )
    }
    if (dragRunning) {
        val level = state.intensity.coerceIn(0, 100)
        return DeviceHudView(
            active = true,
            strength = level,
            countdown = "∞",
            mode = "指滑",
            loop = "关",
            durationText = "持续",
            title = "指滑遥控中",
            summary = "强度 $level / 100",
        )
    }
    if (state.running == true) {
        val strength = state.intensity.coerceIn(0, 100)
        val modeValue = state.mode
        val preset = modeValue != null && modeValue in 1..10
        val mode = if (preset) presetModeLabel(modeValue) else "恒定"
        val title: String
        val summary: String
        when {
            state.aiControlled -> {
                title = "AI 控制中"
                summary = "AI 正在控制设备 · 强度 $strength / 100"
            }
            state.interfaceControlled -> {
                title = "接口控制中"
                summary = "接口正在控制设备 · 强度 $strength / 100"
            }
            preset -> {
                title = "预设模式中"
                summary = "${mode}输出中"
            }
            else -> {
                title = "震动中"
                summary = "恒定输出中 · 强度 $strength / 100"
            }
        }
        return DeviceHudView(
            active = true,
            strength = strength,
            countdown = "∞",
            mode = mode,
            loop = "关",
            durationText = "持续",
            title = title,
            summary = summary,
        )
    }
    return DeviceHudView(
        active = false,
        strength = state.intensity.coerceIn(0, 100),
        countdown = "--",
        mode = "待机",
        loop = "关",
        durationText = "--",
        title = if (state.connected) "设备待机" else "设备未连接",
        summary = if (state.connected) "已连接，等待控制指令" else "等待连接设备",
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
    val colors = pulseColors

    Surface(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 10.dp, vertical = 4.dp)
            .clickable(onClick = onClick)
            .testTag("device-status-mini"),
        shape = RoundedCornerShape(22.dp),
        color = colors.surface,
        border = BorderStroke(
            1.dp,
            if (view.active) colors.accentBorder else colors.border,
        ),
        tonalElevation = 0.dp,
    ) {
        Column(
            modifier = Modifier.padding(horizontal = 14.dp, vertical = 6.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    "${view.strength}",
                    fontFamily = FontFamily.Serif,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 22.sp,
                    lineHeight = 24.sp,
                    maxLines = 1,
                    softWrap = false,
                    color = if (view.active) colors.accent else colors.fg,
                    modifier = Modifier.testTag("device-status-intensity"),
                )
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
                        .weight(1f)
                        .height(26.dp)
                        .testTag("device-status-waveform"),
                )
                Column(
                    horizontalAlignment = Alignment.End,
                    verticalArrangement = Arrangement.spacedBy(1.dp),
                ) {
                    Text(
                        view.title,
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = FontWeight.SemiBold,
                        color = if (view.active) colors.accent else colors.muted,
                        maxLines = 1,
                        softWrap = false,
                        modifier = Modifier.testTag("device-status-mini-title"),
                    )
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        if (view.countdown != "--" && view.countdown.isNotBlank()) {
                            Text(
                                view.countdown,
                                style = MaterialTheme.typography.labelSmall,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                softWrap = false,
                                modifier = Modifier.testTag("device-status-countdown"),
                            )
                        }
                        Text(
                            "${view.mode} · 循环 ${view.loop}",
                            style = MaterialTheme.typography.labelSmall,
                            color = colors.accent,
                            maxLines = 1,
                            softWrap = false,
                            modifier = Modifier.testTag("device-status-mode"),
                        )
                    }
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    "地点 $location",
                    style = MaterialTheme.typography.labelSmall,
                    color = colors.muted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier
                        .weight(1f)
                        .testTag("device-status-location"),
                )
                Text(
                    "时间 $time",
                    style = MaterialTheme.typography.labelSmall,
                    color = colors.muted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier
                        .weight(1.4f)
                        .testTag("device-status-time"),
                )
                val pillError = heartbeatError ?: if (heartbeatOn && !device.connected) "未连接设备" else null
                val pillColor = if (pillError != null) {
                    colors.err
                } else if (heartbeatOn) {
                    colors.accent
                } else {
                    colors.muted
                }
                Surface(
                    modifier = Modifier
                        .clickable(onClick = onToggleHeartbeat)
                        .testTag("heartbeat-btn"),
                    shape = RoundedCornerShape(999.dp),
                    color = pillColor.copy(alpha = if (heartbeatOn) 0.14f else 0.06f),
                    border = BorderStroke(1.dp, pillColor.copy(alpha = if (heartbeatOn) 0.45f else 0.22f)),
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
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
    val colors = pulseColors

    Surface(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 10.dp, vertical = 4.dp),
        shape = RoundedCornerShape(24.dp),
        color = colors.surface,
        border = BorderStroke(1.dp, colors.border),
        tonalElevation = 0.dp,
        shadowElevation = 8.dp,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(max = 380.dp)
                .verticalScroll(rememberScrollState())
                .padding(12.dp)
                .testTag("device-status-full"),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Row(
                    modifier = Modifier.weight(1f),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(8.dp)
                            .background(
                                if (view.active) colors.accent else colors.muted,
                                CircleShape,
                            ),
                    )
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            view.title,
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            modifier = Modifier.testTag("device-status-full-title"),
                        )
                        Text(
                            view.summary,
                            style = MaterialTheme.typography.labelSmall,
                            color = colors.muted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.testTag("device-status-summary"),
                        )
                    }
                }
                Surface(
                    modifier = Modifier
                        .clickable(enabled = view.active, onClick = onStop)
                        .testTag("device-status-stop"),
                    shape = RoundedCornerShape(999.dp),
                    color = if (view.active) colors.accent else colors.surface2,
                    border = BorderStroke(
                        1.dp,
                        if (view.active) colors.accent else colors.border,
                    ),
                ) {
                    Text(
                        "停止",
                        style = MaterialTheme.typography.labelMedium,
                        fontWeight = FontWeight.SemiBold,
                        color = if (view.active) colors.onAccent else colors.muted,
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 5.dp),
                    )
                }
                Surface(
                    modifier = Modifier
                        .clickable(onClick = onCollapse)
                        .testTag("device-status-collapse"),
                    shape = RoundedCornerShape(999.dp),
                    color = colors.surface2,
                    border = BorderStroke(1.dp, colors.border),
                ) {
                    Text(
                        "收起",
                        style = MaterialTheme.typography.labelMedium,
                        color = colors.fg,
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 5.dp),
                    )
                }
            }

            Text(
                "震动",
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.testTag("device-status-section-vibration"),
            )
            Surface(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(18.dp),
                color = colors.surface2,
                border = BorderStroke(1.dp, colors.borderSoft),
            ) {
                DeviceWaveform(
                    wave = device.wave,
                    steps = device.waveSteps,
                    strength = view.strength / 100.0,
                    active = view.active,
                    showGrid = true,
                    showFrame = false,
                    dynamic = true,
                    history = history,
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(68.dp)
                        .padding(8.dp)
                        .testTag("device-status-full-waveform"),
                )
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                HudStatTile("强度", "${view.strength} / 100", Modifier.weight(1f), accent = true)
                HudStatTile("倒计时", view.countdown, Modifier.weight(1f))
                HudStatTile("模式", view.mode, Modifier.weight(1f))
                HudStatTile("循环", view.loop, Modifier.weight(1f))
            }
            HorizontalDivider(color = colors.borderSoft)

            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    "记忆表",
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier
                        .weight(1f)
                        .testTag("device-status-section-memory"),
                )
                if (tables.isNotEmpty()) {
                    Text(
                        "${tables.size} 张",
                        style = MaterialTheme.typography.labelSmall,
                        color = colors.muted,
                    )
                }
            }
            if (tables.isEmpty()) {
                Text(
                    "当前会话暂无记忆表",
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.muted,
                )
            } else {
                orderedHudTables(tables).forEach { table ->
                    val expanded = table.summary.id in expandedTables
                    Surface(
                        modifier = Modifier
                            .fillMaxWidth()
                            .testTag("device-status-table-${table.summary.id}"),
                        shape = RoundedCornerShape(16.dp),
                        color = colors.surface2,
                        border = BorderStroke(1.dp, colors.borderSoft),
                    ) {
                        Column(
                            modifier = Modifier.padding(10.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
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
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                Text(
                                    if (expanded) "▾" else "▸",
                                    style = MaterialTheme.typography.labelMedium,
                                    color = colors.accent,
                                )
                                Text(
                                    table.summary.name,
                                    style = MaterialTheme.typography.titleSmall,
                                    fontWeight = FontWeight.Medium,
                                    modifier = Modifier.weight(1f),
                                )
                                Surface(
                                    shape = RoundedCornerShape(999.dp),
                                    color = colors.accentSoft,
                                    border = BorderStroke(1.dp, colors.accentBorder),
                                ) {
                                    Text(
                                        "${table.rows.size} 行",
                                        style = MaterialTheme.typography.labelSmall,
                                        color = colors.accent,
                                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
                                    )
                                }
                            }
                            if (expanded) {
                                if (table.rows.isEmpty()) {
                                    Text(
                                        "这张表还没有数据",
                                        style = MaterialTheme.typography.bodySmall,
                                        color = colors.muted,
                                    )
                                } else {
                                    table.rows.forEach { row ->
                                        val entries = memoryFieldEntries(table.summary.columns, row)
                                        Surface(
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .testTag("device-status-row-${table.summary.id}-${row.rowId}"),
                                            shape = RoundedCornerShape(12.dp),
                                            color = colors.surface,
                                            border = BorderStroke(1.dp, colors.borderSoft),
                                        ) {
                                            Column(
                                                modifier = Modifier.padding(10.dp),
                                                verticalArrangement = Arrangement.spacedBy(8.dp),
                                            ) {
                                                if (entries.isEmpty()) {
                                                    Text("（空行）", style = MaterialTheme.typography.bodySmall)
                                                } else {
                                                    entries.chunked(2).forEach { pair ->
                                                        Row(
                                                            modifier = Modifier.fillMaxWidth(),
                                                            horizontalArrangement = Arrangement.spacedBy(10.dp),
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
                                                                        color = colors.muted,
                                                                    )
                                                                    Text(
                                                                        value,
                                                                        style = MaterialTheme.typography.bodySmall,
                                                                        color = colors.fg,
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
private fun HudStatTile(
    label: String,
    value: String,
    modifier: Modifier = Modifier,
    accent: Boolean = false,
) {
    val colors = pulseColors
    Surface(
        modifier = modifier,
        shape = RoundedCornerShape(14.dp),
        color = colors.surface2,
        border = BorderStroke(1.dp, colors.borderSoft),
    ) {
        Column(
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                label,
                style = MaterialTheme.typography.labelSmall,
                color = colors.muted,
            )
            Text(
                value,
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
                fontFamily = if (accent) FontFamily.Serif else FontFamily.Default,
                color = if (accent) colors.accent else colors.fg,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
internal fun DeviceWaveform(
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
    val colors = pulseColors
    val lineColor = if (active) colors.accent else colors.borderStrong
    val gridColor = if (active) {
        colors.accent.copy(alpha = 0.16f)
    } else {
        colors.borderSoft
    }

    Canvas(modifier = modifier) {
        val width = size.width
        val height = size.height
        if (width <= 0f || height <= 0f) return@Canvas
        if (showFrame) {
            val corner = CornerRadius(12.dp.toPx(), 12.dp.toPx())
            drawRoundRect(
                color = colors.surface2,
                cornerRadius = corner,
            )
            drawRoundRect(
                color = if (active) colors.accent.copy(alpha = 0.35f) else colors.borderSoft,
                cornerRadius = corner,
                style = Stroke(width = 1f),
            )
        }
        if (showGrid) {
            for (i in 1..3) {
                val y = height * i / 4f
                drawLine(gridColor, Offset(0f, y), Offset(width, y), strokeWidth = 1f)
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
        if (points.isEmpty()) return@Canvas

        val baseY = height - 1f
        if (!active) {
            drawLine(
                color = colors.borderStrong.copy(alpha = 0.6f),
                start = Offset(0f, baseY),
                end = Offset(width, baseY),
                strokeWidth = 1.5f,
            )
            return@Canvas
        }

        val line = Path()
        val fill = Path()
        line.moveTo(points.first().x, points.first().y)
        fill.moveTo(points.first().x, height)
        fill.lineTo(points.first().x, points.first().y)
        for (i in 1 until points.size) {
            val prev = points[i - 1]
            val current = points[i]
            val controlX = (prev.x + current.x) / 2f
            line.cubicTo(controlX, prev.y, controlX, current.y, current.x, current.y)
            fill.cubicTo(controlX, prev.y, controlX, current.y, current.x, current.y)
        }
        fill.lineTo(points.last().x, height)
        fill.close()
        drawPath(
            fill,
            brush = Brush.verticalGradient(
                colors = listOf(lineColor.copy(alpha = 0.22f), lineColor.copy(alpha = 0.14f), Color.Transparent),
                startY = 0f,
                endY = height,
            ),
        )
        drawPath(
            line,
            color = lineColor.copy(alpha = 0.14f),
            style = Stroke(width = 6f),
        )
        drawPath(line, lineColor, style = Stroke(width = 1.75.dp.toPx()))
        val last = points.last()
        drawCircle(lineColor.copy(alpha = 0.22f), radius = 7f, center = last)
        drawCircle(lineColor, radius = 3.5f, center = last)
        drawCircle(colors.bg, radius = 1.4f, center = last)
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
