package com.pulsemuse.android.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.withFrameNanos
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.pulsemuse.android.DeviceController
import com.pulsemuse.android.ble.BlePermissions
import com.pulsemuse.android.formatWaveSeconds
import com.pulsemuse.android.waveProgressText
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

@Composable
private fun DeviceListScrollbar(scroll: ScrollState, modifier: Modifier = Modifier) {
    val max = scroll.maxValue
    if (max <= 0) return
    val viewport = scroll.viewportSize.coerceAtLeast(1)
    val thumbFraction = (viewport.toFloat() / (viewport + max)).coerceIn(0.12f, 1f)
    BoxWithConstraints(modifier = modifier.width(6.dp)) {
        val maxHeightPx = with(LocalDensity.current) { maxHeight.toPx() }
        val thumbHeight = maxHeight * thumbFraction
        val offset = (maxHeight - thumbHeight) * (scroll.value.toFloat() / max)
        val track = (maxHeightPx - maxHeightPx * thumbFraction).coerceAtLeast(1f)
        Box(
            modifier = Modifier
                .width(6.dp)
                .height(thumbHeight)
                .offset(y = offset)
                .background(
                    MaterialTheme.colorScheme.primary.copy(alpha = 0.45f),
                    RoundedCornerShape(3.dp),
                )
                .pointerInput(max, maxHeightPx, thumbFraction) {
                    detectDragGestures { change, dragAmount ->
                        change.consume()
                        scroll.dispatchRawDelta((dragAmount.y / track) * max)
                    }
                },
        )
    }
}

fun phaseLabel(phase: String): String = when (phase) {
    "connected" -> "已连接"
    "connecting" -> "连接中…"
    else -> "未连接"
}

private enum class ControlTab(val label: String, val tag: String) {
    Intensity("恒定", "control-tab-intensity"),
    Wave("序列", "control-tab-wave"),
    Sound("声音共鸣", "control-tab-sound"),
    Drag("指滑遥控", "control-tab-drag"),
}

@Composable
private fun ControlModeTabs(
    selected: ControlTab,
    running: Set<ControlTab>,
    onSelect: (ControlTab) -> Unit,
) {
    val colors = pulseColors
    Surface(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(999.dp),
        color = colors.surface2,
        border = BorderStroke(1.dp, colors.border),
    ) {
        Row(
            modifier = Modifier.padding(4.dp).selectableGroup(),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            ControlTab.values().forEach { tab ->
                val isSelected = tab == selected
                Surface(
                    modifier = Modifier
                        .weight(1f)
                        .selectable(
                            selected = isSelected,
                            role = Role.Tab,
                            onClick = { onSelect(tab) },
                        )
                        .testTag(tab.tag),
                    shape = RoundedCornerShape(999.dp),
                    color = if (isSelected) colors.accentSoft else Color.Transparent,
                    border = if (isSelected) BorderStroke(1.dp, colors.accentBorder) else null,
                ) {
                    Row(
                        modifier = Modifier.padding(vertical = 10.dp),
                        horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            tab.label,
                            style = MaterialTheme.typography.labelMedium,
                            fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Normal,
                            color = if (isSelected) colors.accent else colors.muted,
                            maxLines = 1,
                        )
                        if (tab in running) {
                            Box(
                                modifier = Modifier
                                    .size(6.dp)
                                    .background(colors.accent, CircleShape),
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ControlDashboardCard(
    controller: DeviceController,
    history: WaveHistory,
    outputActive: Boolean,
    dragRunning: Boolean,
    onStart: () -> Unit,
    onDisconnect: () -> Unit,
    onStop: () -> Unit,
) {
    val device = controller.state
    val view = deriveDeviceHudView(device, dragRunning)
    val colors = pulseColors
    PulseCard(modifier = Modifier.fillMaxWidth().testTag("control-dashboard")) {
        Column(
            modifier = Modifier.padding(18.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                DeviceHudHeading(
                    view = view,
                    modifier = Modifier.weight(1f),
                    titleStyle = MaterialTheme.typography.titleMedium,
                    titleTag = "dashboard-title",
                    summaryTag = "dashboard-summary",
                    idleDotColor = colors.ok,
                )
                Surface(
                    shape = RoundedCornerShape(999.dp),
                    color = colors.surface2,
                    border = BorderStroke(1.dp, colors.border),
                ) {
                    Text(
                        device.battery?.let { "$it%" } ?: "--",
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier
                            .padding(horizontal = 10.dp, vertical = 4.dp)
                            .testTag("dashboard-battery"),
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
                        "状态：${phaseLabel(device.phase)}",
                        style = MaterialTheme.typography.labelSmall,
                        color = colors.muted,
                        maxLines = 1,
                        modifier = Modifier.testTag("connection-status"),
                    )
                    Text(
                        "${device.selectedName.ifBlank { "TF-ROCK" }} · ${device.selectedAddress ?: "--"}",
                        style = MaterialTheme.typography.labelSmall,
                        color = colors.muted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.testTag("dashboard-address"),
                    )
                }
                if (device.caps.heat) {
                    Text("加热", style = MaterialTheme.typography.labelSmall, color = colors.muted)
                    Switch(
                        checked = device.heating == true,
                        onCheckedChange = { controller.setHeat(it) },
                        enabled = device.connected,
                        modifier = Modifier.testTag("heat-switch"),
                    )
                    Text(
                        if (device.heating == true) "开" else "关",
                        style = MaterialTheme.typography.labelSmall,
                        color = colors.muted,
                        modifier = Modifier.testTag("heat-value"),
                    )
                }
            }
            DeviceHudWaveform(
                device = device,
                view = view,
                history = history,
                levels = waveformLevels(device, dragRunning),
                testTag = "dashboard-waveform",
                height = 96.dp,
                showGrid = true,
                showFrame = false,
                contentPadding = 8.dp,
                containerShape = RoundedCornerShape(16.dp),
            )
            DeviceHudStatsRow(
                view = view,
                tags = HudStatTags(
                    strength = "dashboard-strength",
                    countdown = "dashboard-countdown",
                    mode = "dashboard-mode",
                    loop = "dashboard-loop",
                ),
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                PulseOutlinedButton(
                    modifier = Modifier.weight(1f).testTag("dashboard-stop"),
                    enabled = device.connected,
                    onClick = { if (outputActive) onStop() else onStart() },
                ) {
                    Text(if (outputActive) "停止" else "启动")
                }
                PulseButton(
                    modifier = Modifier.weight(1f).testTag("dashboard-disconnect"),
                    onClick = onDisconnect,
                ) {
                    Text("断开连接")
                }
            }
        }
    }
}

/** Nightstand signature: 6dp amber lamp band with a glowing round thumb. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun LampSlider(
    value: Float,
    onValueChange: (Float) -> Unit,
    enabled: Boolean,
    modifier: Modifier = Modifier,
    onValueChangeFinished: (() -> Unit)? = null,
) {
    val colors = pulseColors
    Slider(
        value = value,
        onValueChange = onValueChange,
        onValueChangeFinished = onValueChangeFinished,
        valueRange = 0f..100f,
        enabled = enabled,
        modifier = modifier,
        colors = SliderDefaults.colors(
            thumbColor = colors.accent,
            activeTrackColor = colors.accent,
            inactiveTrackColor = colors.track,
            disabledThumbColor = colors.muted,
            disabledActiveTrackColor = colors.muted.copy(alpha = 0.5f),
            disabledInactiveTrackColor = colors.track,
        ),
        thumb = {
            Box(
                modifier = Modifier
                    .size(26.dp)
                    .background(colors.accent.copy(alpha = 0.18f), CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    modifier = Modifier
                        .size(18.dp)
                        .background(colors.surface, CircleShape)
                        .border(
                            2.dp,
                            if (enabled) colors.accent else colors.muted,
                            CircleShape,
                        ),
                )
            }
        },
        track = { sliderState ->
            val range = sliderState.valueRange
            val fraction = if (range.endInclusive > range.start) {
                ((sliderState.value - range.start) / (range.endInclusive - range.start))
                    .coerceIn(0f, 1f)
            } else {
                0f
            }
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(6.dp)
                    .clip(RoundedCornerShape(3.dp))
                    .background(colors.track),
            ) {
                if (fraction > 0f) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth(fraction)
                            .fillMaxHeight()
                            .background(
                                Brush.horizontalGradient(
                                    listOf(colors.accent.copy(alpha = 0.45f), colors.accent),
                                ),
                            ),
                    )
                }
            }
        },
    )
}

@Composable
private fun ChannelLevelSlider(
    label: String,
    value: Float,
    enabled: Boolean,
    testTag: String,
    onChange: (Float) -> Unit,
    onEditFinished: () -> Unit = {},
) {
    val colors = pulseColors
    Column(
        modifier = Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                label,
                style = MaterialTheme.typography.labelMedium,
                modifier = Modifier.weight(1f),
            )
            Text(
                "${value.roundToInt()} / 100",
                style = MaterialTheme.typography.labelMedium,
                color = colors.accent,
                modifier = Modifier.testTag("$testTag-value"),
            )
        }
        LampSlider(
            value = value,
            onValueChange = onChange,
            enabled = enabled,
            modifier = Modifier.fillMaxWidth().testTag("$testTag-slider"),
            onValueChangeFinished = onEditFinished,
        )
    }
}

@Composable
fun ControlScreen(
    controller: DeviceController,
    permissions: BluetoothPermissionUi,
    soundPermissions: SoundPermissionUi,
    polling: Boolean = true,
    onStop: () -> Unit = { controller.stop() },
) {
    val state = controller.state
    val colors = pulseColors
    val waveHistory = controller.waveHistory
    var activeTab by remember { mutableStateOf(ControlTab.Intensity) }
    if (polling) {
        LaunchedEffect(controller) {
            while (isActive) {
                controller.refresh()
                delay(300)
            }
        }
    }
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 12.dp)
            .testTag("screen-control"),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text("控制", style = MaterialTheme.typography.headlineMedium)

        val scope = rememberCoroutineScope()
        var pendingIntensity by remember { mutableFloatStateOf(state.intensity.toFloat()) }
        var pendingStretch by remember { mutableFloatStateOf(state.stretchLevel.toFloat()) }
        var pendingVibrationA by remember { mutableFloatStateOf(state.vibrationALevel.toFloat()) }
        var pendingVibrationB by remember { mutableFloatStateOf(state.vibrationBLevel.toFloat()) }
        var channelEditing by remember { mutableStateOf(false) }
        var liveSync by remember { mutableStateOf(false) }
        var sliderJob by remember { mutableStateOf<Job?>(null) }
        var dragRunning by remember { mutableStateOf(false) }
        var strengthText by remember { mutableStateOf("30") }
        var stretchText by remember { mutableStateOf("0") }
        var secondVibrationText by remember { mutableStateOf("0") }
        var secondsText by remember { mutableStateOf("5") }
        val active = state.running == true || state.wave.active || state.soundOn || dragRunning
        fun cancelSliderSync() {
            sliderJob?.cancel()
            sliderJob = null
        }
        fun stopOutput() {
            cancelSliderSync()
            liveSync = false
            dragRunning = false
            onStop()
        }
        fun pushPendingLevels() {
            if (state.caps.stretch) {
                controller.setLevels(
                    pendingStretch.roundToInt(),
                    pendingVibrationA.roundToInt(),
                    pendingVibrationB.roundToInt(),
                )
            } else {
                controller.setIntensity(pendingIntensity.roundToInt())
            }
        }
        fun scheduleLivePush(delayMs: Long = 80) {
            if (liveSync && state.connected) {
                cancelSliderSync()
                sliderJob = scope.launch {
                    delay(delayMs)
                    if (liveSync && state.connected) pushPendingLevels()
                }
            }
        }
        fun scheduleChannelPush() {
            if (!state.connected || state.soundOn || state.wave.active || dragRunning) return
            cancelSliderSync()
            // 在发起时捕获目标值，避免轮询回写把拖到 0 的目标覆盖成旧值。
            val targetStretch = pendingStretch.roundToInt()
            val targetA = pendingVibrationA.roundToInt()
            val targetB = pendingVibrationB.roundToInt()
            sliderJob = scope.launch {
                delay(80)
                controller.setLevels(targetStretch, targetA, targetB)
            }
        }
        LaunchedEffect(state.intensity) { pendingIntensity = state.intensity.toFloat() }
        // 仅在用户正在拖动该通道滑块时跳过回写，松手后状态变化仍会正常同步。
        LaunchedEffect(state.stretchLevel) {
            if (!channelEditing) pendingStretch = state.stretchLevel.toFloat()
        }
        LaunchedEffect(state.vibrationALevel) {
            if (!channelEditing) pendingVibrationA = state.vibrationALevel.toFloat()
        }
        LaunchedEffect(state.vibrationBLevel) {
            if (!channelEditing) pendingVibrationB = state.vibrationBLevel.toFloat()
        }
        LaunchedEffect(state.connected) {
            if (state.connected) {
                pendingIntensity = state.intensity.toFloat()
                pendingStretch = state.stretchLevel.toFloat()
                pendingVibrationA = state.vibrationALevel.toFloat()
                pendingVibrationB = state.vibrationBLevel.toFloat()
                channelEditing = false
            }
        }
        LaunchedEffect(active, state.connected) {
            if (!active || !state.connected) {
                cancelSliderSync()
                liveSync = false
            }
        }
        val hudView = deriveDeviceHudView(state, dragRunning)
        val waveLevels = currentWaveLevels(state, dragRunning)
        RecordWaveHistory(
            active = hudView.active,
            stretch = waveLevels.first,
            vibeA = waveLevels.second,
            vibeB = waveLevels.third,
            history = waveHistory,
        )

        if (!permissions.granted) {
            PulseCard(modifier = Modifier.fillMaxWidth().testTag("permission-explanation")) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text("蓝牙权限说明", style = MaterialTheme.typography.titleMedium)
                    Text(BlePermissions.EXPLANATION, style = MaterialTheme.typography.bodyMedium)
                    PulseButton(
                        modifier = Modifier.testTag("request-permissions"),
                        onClick = permissions::requestPermissions,
                    ) {
                        Text("授予蓝牙权限")
                    }
                }
            }
            return@Column
        }

        if (!permissions.bluetoothEnabled) {
            PulseCard(modifier = Modifier.fillMaxWidth().testTag("bluetooth-disabled")) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text("蓝牙未开启", style = MaterialTheme.typography.titleMedium)
                    Text("请开启蓝牙后扫描并连接设备。", style = MaterialTheme.typography.bodyMedium)
                    PulseButton(
                        modifier = Modifier.testTag("enable-bluetooth"),
                        onClick = permissions::enableBluetooth,
                    ) {
                        Text("开启蓝牙")
                    }
                }
            }
        }

        if (state.connected) {
            ControlDashboardCard(
                controller = controller,
                history = waveHistory,
                outputActive = active,
                dragRunning = dragRunning,
                onStart = {
                    cancelSliderSync()
                    liveSync = true
                    pushPendingLevels()
                },
                onDisconnect = { controller.disconnect() },
                onStop = { stopOutput() },
            )
        } else PulseCard(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text("设备连接", style = MaterialTheme.typography.titleMedium)
                Text(
                    "状态：${phaseLabel(state.phase)}" +
                        (state.battery?.let { " · 电量 $it%" } ?: ""),
                    modifier = Modifier.testTag("connection-status"),
                )
                Text(
                    if (!state.selectedAddress.isNullOrBlank()) {
                        "已选择：${state.selectedName}（${state.selectedAddress}）"
                    } else {
                        "请先扫描并选择设备"
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.muted,
                )
                state.error?.let { message ->
                    Text(
                        message,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.testTag("connection-error"),
                    )
                }
                state.scanError?.let { message ->
                    Text(
                        message,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.testTag("scan-error"),
                    )
                }
                if (state.devices.isNotEmpty()) {
                    val listScroll = rememberScrollState()
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(max = 200.dp),
                    ) {
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .verticalScroll(listScroll)
                                .padding(end = 12.dp),
                        ) {
                            state.devices.forEach { device ->
                                val selected = device.address == state.selectedAddress
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .testTag("device-${device.address}")
                                        .clickable { controller.select(device) }
                                        .padding(vertical = 4.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    RadioButton(
                                        selected = selected,
                                        onClick = { controller.select(device) },
                                    )
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(device.name, style = MaterialTheme.typography.bodyMedium)
                                        Text(
                                            device.address + (device.rssi?.let { " · RSSI $it" } ?: ""),
                                            style = MaterialTheme.typography.bodySmall,
                                            color = colors.muted,
                                        )
                                    }
                                }
                            }
                        }
                        DeviceListScrollbar(
                            scroll = listScroll,
                            modifier = Modifier.align(Alignment.CenterEnd).fillMaxHeight(),
                        )
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PulseButton(
                        modifier = Modifier.weight(1f).testTag("scan-button"),
                        enabled = !state.scanning && permissions.bluetoothEnabled && state.phase != "connecting",
                        onClick = { controller.scan() },
                    ) {
                        Text(if (state.scanning) "扫描中…" else "扫描设备")
                    }
                    PulseButton(
                        modifier = Modifier.weight(1f).testTag("connect-button"),
                        enabled = state.deviceChosen && !state.selectedAddress.isNullOrBlank() && state.phase != "connecting",
                        onClick = { controller.connectSelected() },
                    ) {
                        Text("连接")
                    }
                }
                Text("设备类型", style = MaterialTheme.typography.labelLarge)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    val kindChipsEnabled = !state.connected && state.phase != "connecting"
                    FilterChip(
                        selected = state.deviceKind == "tfrock",
                        onClick = { controller.selectDeviceKind("tfrock") },
                        enabled = kindChipsEnabled,
                        label = { Text("TF-ROCK") },
                        modifier = Modifier.testTag("device-kind-tfrock"),
                    )
                    FilterChip(
                        selected = state.deviceKind == "afterkiss",
                        onClick = { controller.selectDeviceKind("afterkiss") },
                        enabled = kindChipsEnabled,
                        label = { Text("AfterKiss") },
                        modifier = Modifier.testTag("device-kind-afterkiss"),
                    )
                }
            }
        }

        ControlModeTabs(
            selected = activeTab,
            running = setOfNotNull(
                ControlTab.Intensity.takeIf {
                    state.running == true && !state.wave.active && !state.soundOn && !dragRunning
                },
                ControlTab.Wave.takeIf { state.wave.active },
                ControlTab.Sound.takeIf { state.soundOn },
                ControlTab.Drag.takeIf { dragRunning },
            ),
            onSelect = { activeTab = it },
        )

        state.actionError?.let { message ->
            Text(
                message,
                color = MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.testTag("action-error"),
            )
        }

        if (activeTab == ControlTab.Intensity) {
        if (state.caps.stretch) {
            val slidersEnabled = state.connected && !state.soundOn && !state.wave.active && !dragRunning
            PulseCard(modifier = Modifier.fillMaxWidth().testTag("multi-channel-card")) {
                Column(
                    modifier = Modifier.padding(horizontal = 18.dp, vertical = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text("三通道强度", style = MaterialTheme.typography.titleMedium)
                    Text(
                        "伸缩 / 震动 1 / 震动 2 分别调节（0–100）",
                        style = MaterialTheme.typography.labelSmall,
                        color = colors.muted,
                    )
                    val finishEdit = {
                        channelEditing = false
                        scheduleChannelPush()
                    }
                    ChannelLevelSlider(
                        label = "伸缩",
                        value = pendingStretch,
                        enabled = slidersEnabled,
                        testTag = "stretch",
                        onChange = {
                            channelEditing = true
                            pendingStretch = it
                            scheduleChannelPush()
                        },
                        onEditFinished = finishEdit,
                    )
                    ChannelLevelSlider(
                        label = "震动 1",
                        value = pendingVibrationA,
                        enabled = slidersEnabled,
                        testTag = "vibration-a",
                        onChange = {
                            channelEditing = true
                            pendingVibrationA = it
                            scheduleChannelPush()
                        },
                        onEditFinished = finishEdit,
                    )
                    ChannelLevelSlider(
                        label = "震动 2",
                        value = pendingVibrationB,
                        enabled = slidersEnabled,
                        testTag = "vibration-b",
                        onChange = {
                            channelEditing = true
                            pendingVibrationB = it
                            scheduleChannelPush()
                        },
                        onEditFinished = finishEdit,
                    )
                }
            }
        } else {
        PulseCard(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(horizontal = 18.dp, vertical = 12.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Column {
                    Text(
                        "当前强度",
                        style = MaterialTheme.typography.titleMedium,
                    )
                    Text(
                        "强度 ${pendingIntensity.roundToInt()} / 100",
                        style = MaterialTheme.typography.labelSmall,
                        color = colors.muted,
                        modifier = Modifier.testTag("intensity-value"),
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text(
                        "${pendingIntensity.roundToInt()}",
                        style = MaterialTheme.typography.displayMedium,
                        color = if (state.connected) colors.accent else colors.muted,
                        modifier = Modifier.testTag("intensity-number"),
                    )
                    LampSlider(
                        value = pendingIntensity,
                        onValueChange = { next ->
                            pendingIntensity = next
                            if (liveSync && state.connected) {
                                cancelSliderSync()
                                val target = next.roundToInt()
                                sliderJob = scope.launch {
                                    delay(80)
                                    if (liveSync && state.connected) {
                                        controller.setIntensity(target)
                                    }
                                }
                            }
                        },
                        enabled = state.connected && (!active || liveSync),
                        modifier = Modifier.weight(1f).testTag("intensity-slider"),
                    )
                }
            }
        }
        }

        if (state.caps.presets) {
        PulseCard(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text("预设模式", style = MaterialTheme.typography.titleMedium)
                Text(
                    "当前模式：${currentControlModeLabel(state, dragRunning)}",
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.muted,
                    modifier = Modifier.testTag("mode-value"),
                )
                (1..10).chunked(5).forEach { rowModes ->
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        rowModes.forEach { mode ->
                            PulseOutlinedButton(
                                modifier = Modifier
                                    .weight(1f)
                                    .testTag("preset-$mode"),
                                enabled = state.connected,
                                highlighted = state.mode == mode,
                                onClick = {
                                    cancelSliderSync()
                                    liveSync = false
                                    controller.setMode(mode)
                                },
                            ) {
                                Text(mode.toString())
                            }
                        }
                    }
                }
            }
        }
        }
        }

        if (activeTab == ControlTab.Wave) {
        PulseCard(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text("波形序列", style = MaterialTheme.typography.titleMedium)
                if (state.caps.stretch) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        OutlinedTextField(
                            value = stretchText,
                            onValueChange = { stretchText = it },
                            label = { Text("伸缩") },
                            singleLine = true,
                            modifier = Modifier.weight(1f).testTag("wave-stretch-input"),
                        )
                        OutlinedTextField(
                            value = strengthText,
                            onValueChange = { strengthText = it },
                            label = { Text("震动1") },
                            singleLine = true,
                            modifier = Modifier.weight(1f).testTag("wave-strength-input"),
                        )
                        OutlinedTextField(
                            value = secondVibrationText,
                            onValueChange = { secondVibrationText = it },
                            label = { Text("震动2") },
                            singleLine = true,
                            modifier = Modifier.weight(1f).testTag("wave-vibration-b-input"),
                        )
                        OutlinedTextField(
                            value = secondsText,
                            onValueChange = { secondsText = it },
                            label = { Text("秒") },
                            singleLine = true,
                            modifier = Modifier.weight(0.9f).testTag("wave-seconds-input"),
                        )
                    }
                } else {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        OutlinedTextField(
                            value = strengthText,
                            onValueChange = { strengthText = it },
                            label = { Text("强度") },
                            singleLine = true,
                            modifier = Modifier
                                .weight(1f)
                                .testTag("wave-strength-input"),
                        )
                        OutlinedTextField(
                            value = secondsText,
                            onValueChange = { secondsText = it },
                            label = { Text("秒") },
                            singleLine = true,
                            modifier = Modifier
                                .weight(1f)
                                .testTag("wave-seconds-input"),
                        )
                    }
                }
                PulseButton(
                    modifier = Modifier.testTag("wave-add-step"),
                    onClick = {
                        if (state.caps.stretch) {
                            controller.addWaveStep(
                                strength = strengthText.toDoubleOrNull() ?: Double.NaN,
                                seconds = secondsText.toDoubleOrNull() ?: Double.NaN,
                                stretch = stretchText.toDoubleOrNull() ?: Double.NaN,
                                vibrationB = secondVibrationText.toDoubleOrNull() ?: Double.NaN,
                            )
                        } else {
                            controller.addWaveStep(
                                strengthText.toDoubleOrNull() ?: Double.NaN,
                                secondsText.toDoubleOrNull() ?: Double.NaN,
                            )
                        }
                    },
                ) {
                    Text("添加步骤")
                }
                if (state.waveSteps.isEmpty()) {
                    Text(
                        "尚未添加步骤",
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.muted,
                        modifier = Modifier.testTag("wave-empty"),
                    )
                }
                state.waveSteps.forEachIndexed { index, step ->
                    val playing = state.wave.active && state.wave.index.toInt() == index + 1
                    Surface(
                        modifier = Modifier.fillMaxWidth(),
                        shape = RoundedCornerShape(16.dp),
                        color = if (playing) colors.accentSoft else colors.surface2,
                        border = BorderStroke(
                            1.dp,
                            if (playing) colors.accentBorder else colors.borderSoft,
                        ),
                    ) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(start = 12.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Surface(
                                shape = CircleShape,
                                color = if (playing) colors.accent else colors.surface3,
                            ) {
                                Text(
                                    "${index + 1}",
                                    style = MaterialTheme.typography.labelMedium,
                                    fontWeight = FontWeight.SemiBold,
                                    color = if (playing) colors.onAccent else colors.muted,
                                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                                )
                            }
                            Text(
                                if (state.caps.stretch) {
                                    "伸缩 ${step.stretch.roundToInt()} · 震动 ${step.strength.roundToInt()}/${step.vibrationB.roundToInt()} · ${formatWaveSeconds(step.seconds)}s"
                                } else {
                                    "强度 ${step.strength.roundToInt()} · ${formatWaveSeconds(step.seconds)}s"
                                },
                                style = MaterialTheme.typography.bodySmall,
                                color = if (playing) colors.accent else colors.fg,
                                fontWeight = if (playing) FontWeight.SemiBold else FontWeight.Normal,
                                modifier = Modifier
                                    .weight(1f)
                                    .padding(start = 10.dp)
                                    .testTag("wave-step-$index"),
                            )
                            TextButton(
                                modifier = Modifier.testTag("wave-remove-$index"),
                                onClick = { controller.removeWaveStep(index) },
                            ) {
                                Text("删除")
                            }
                        }
                    }
                }
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text("循环")
                    Switch(
                        checked = state.waveLoop,
                        onCheckedChange = controller::setWaveLoop,
                        modifier = Modifier.testTag("wave-loop-switch"),
                    )
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PulseButton(
                        modifier = Modifier.testTag("wave-play-button"),
                        enabled = state.connected && state.waveSteps.isNotEmpty(),
                        onClick = {
                            cancelSliderSync()
                            controller.playWave()
                        },
                    ) {
                        Text("播放波形")
                    }
                    PulseOutlinedButton(
                        modifier = Modifier.testTag("wave-stop-button"),
                        enabled = state.connected,
                        onClick = {
                            cancelSliderSync()
                            controller.stopWave()
                        },
                    ) {
                        Text("停止波形")
                    }
                }
                Text(
                    waveProgressText(state.wave),
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.muted,
                    modifier = Modifier.testTag("wave-progress"),
                )
            }
        }
        }

        if (activeTab == ControlTab.Sound) {
        PulseCard(modifier = Modifier.fillMaxWidth().testTag("sound-card")) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text("声音共鸣", style = MaterialTheme.typography.titleMedium)
                Text(
                    "使用系统音频采集（MediaProjection + AudioPlaybackCapture）驱动震动；" +
                        "每次开启都需要授权，不会自动改用麦克风。",
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.muted,
                )
                PulseButton(
                    modifier = Modifier.testTag("sound-toggle"),
                    enabled = state.connected,
                    onClick = {
                        cancelSliderSync()
                        controller.toggleSound(soundPermissions)
                    },
                ) {
                    Text(if (state.soundOn) "关闭声音共鸣" else "开启声音共鸣")
                }
                Text(
                    "状态：" + if (state.soundOn) "采集中" else "未开启",
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.testTag("sound-status"),
                )
                Text(
                    "敏感度 ${state.sensitivity} / 100",
                    modifier = Modifier.testTag("sensitivity-value"),
                )
                Slider(
                    value = state.sensitivity.toFloat(),
                    onValueChange = { controller.setSensitivity(it.roundToInt()) },
                    valueRange = 0f..100f,
                    modifier = Modifier.testTag("sensitivity-slider"),
                )
                Text(
                    "实时音量 ${state.soundLevel} / 50",
                    modifier = Modifier.testTag("sound-level"),
                )
                state.soundError?.let { message ->
                    Text(
                        message,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.testTag("sound-error"),
                    )
                }
            }
        }
        }

        if (activeTab == ControlTab.Drag) {
            DragControlCard(
                controller = controller,
                enabled = state.connected && !state.soundOn && !state.wave.active,
                onRunningChange = { running ->
                    dragRunning = running
                    if (running) {
                        cancelSliderSync()
                        liveSync = false
                    }
                },
                onStop = { stopOutput() },
            )
        }
    }
}

@Composable
private fun DragControlCard(
    controller: DeviceController,
    enabled: Boolean,
    onRunningChange: (Boolean) -> Unit,
    onStop: () -> Unit,
) {
    val colors = pulseColors
    var dragging by remember { mutableStateOf(false) }
    var value by remember { mutableFloatStateOf(0f) }
    var lastSend by remember { mutableLongStateOf(0L) }
    var lastSample by remember { mutableLongStateOf(0L) }
    var frameMs by remember { mutableLongStateOf(0L) }
    val samples = remember { mutableStateListOf<Pair<Long, Float>>() }

    LaunchedEffect(Unit) {
        while (isActive) {
            withFrameNanos { frameMs = it / 1_000_000L }
            val now = frameMs
            if (dragging && now - lastSample >= 50) {
                samples.add(now to value)
                lastSample = now
            }
            while (samples.isNotEmpty() && samples.first().first < now - 7000L) {
                samples.removeAt(0)
            }
            delay(16)
        }
    }

    fun finishDrag() {
        if (!dragging) return
        dragging = false
        samples.add(frameMs to 0f)
        onRunningChange(false)
        onStop()
    }

    PulseCard(modifier = Modifier.fillMaxWidth().testTag("drag-card")) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    "指滑遥控",
                    style = MaterialTheme.typography.titleMedium,
                    modifier = Modifier.weight(1f),
                )
                Text(
                    "${value.roundToInt()} / 100",
                    style = MaterialTheme.typography.titleMedium,
                    fontFamily = FontFamily.Serif,
                    color = colors.accent,
                    modifier = Modifier.testTag("drag-value"),
                )
            }
            Text(
                "在画布上上下滑动控制强度，越靠上强度越高，左右滑动不影响；松手停止。",
                style = MaterialTheme.typography.bodySmall,
                color = colors.muted,
            )
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(280.dp)
                    .clip(RoundedCornerShape(16.dp))
                    .background(colors.surface2)
                    .border(1.dp, colors.border, RoundedCornerShape(16.dp))
                    .testTag("drag-pad")
                    .pointerInput(enabled) {
                        if (!enabled) return@pointerInput
                        var y = 0f
                        fun levelAt(py: Float): Float =
                            (1f - py / size.height.toFloat().coerceAtLeast(1f)).coerceIn(0f, 1f) * 100f
                        try {
                            detectDragGestures(
                                onDragStart = { offset ->
                                    y = offset.y
                                    dragging = true
                                    value = levelAt(y)
                                    lastSend = frameMs
                                    samples.add(frameMs to value)
                                    controller.setIntensity(value.roundToInt())
                                    onRunningChange(true)
                                },
                                onDrag = { change, dragAmount ->
                                    change.consume()
                                    if (!dragging) return@detectDragGestures
                                    y += dragAmount.y
                                    value = levelAt(y)
                                    val now = frameMs
                                    if (now - lastSample >= 40) {
                                        samples.add(now to value)
                                        lastSample = now
                                    }
                                    if (now - lastSend >= 70) {
                                        lastSend = now
                                        controller.setIntensity(value.roundToInt())
                                    }
                                },
                                onDragEnd = { finishDrag() },
                                onDragCancel = { finishDrag() },
                            )
                        } finally {
                            // enabled 变化会取消手势协程，此时 onDragCancel 不会触发；兜底结束拖动并停止输出。
                            finishDrag()
                        }
                    },
            ) {
                Canvas(modifier = Modifier.fillMaxSize()) {
                    val accent = colors.accent
                    val border = colors.border
                    val padL = 12.dp.toPx()
                    val padR = 12.dp.toPx()
                    val padT = 14.dp.toPx()
                    val padB = 22.dp.toPx()
                    val plotW = max(1f, size.width - padL - padR)
                    val plotH = max(1f, size.height - padT - padB)
                    for (i in 1..3) {
                        val gy = padT + plotH * i / 4f
                        drawLine(border, Offset(padL, gy), Offset(padL + plotW, gy), strokeWidth = 1f)
                    }
                    val now = frameMs
                    val cutoff = now - 6000L
                    val points = samples
                        .filter { it.first >= cutoff }
                        .map { (t, level) ->
                            Offset(
                                padL + ((t - cutoff) / 6000f) * plotW,
                                padT + plotH - (level / 100f) * plotH,
                            )
                        }
                    val currentX = padL + plotW
                    val currentY = padT + plotH - (value / 100f) * plotH
                    val all = if (dragging && (points.isEmpty() || points.last().x < currentX - 1f)) {
                        points + Offset(currentX, currentY)
                    } else points
                    if (all.isNotEmpty()) {
                        val line = Path().apply {
                            moveTo(all.first().x, all.first().y)
                            for (i in 1 until all.size) lineTo(all[i].x, all[i].y)
                        }
                        val fill = Path().apply {
                            addPath(line)
                            lineTo(all.last().x, padT + plotH)
                            lineTo(all.first().x, padT + plotH)
                            close()
                        }
                        drawPath(fill, accent.copy(alpha = if (dragging) 0.2f else 0.08f))
                        drawPath(line, accent, style = Stroke(width = if (dragging) 2.dp.toPx() else 1.4.dp.toPx()))
                    }
                    if (dragging) {
                        drawCircle(accent, radius = 3.5.dp.toPx(), center = Offset(currentX, currentY))
                    }
                }
                if (samples.isEmpty() && !dragging) {
                    Text(
                        if (enabled) "按住并上下滑动" else "连接设备后可用",
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.muted,
                        modifier = Modifier.align(Alignment.Center),
                    )
                }
            }
        }
    }
}
