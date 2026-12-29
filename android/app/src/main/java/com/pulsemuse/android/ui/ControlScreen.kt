package com.pulsemuse.android.ui

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.pulsemuse.android.DeviceController
import com.pulsemuse.android.ble.BlePermissions
import com.pulsemuse.android.formatWaveSeconds
import com.pulsemuse.android.waveProgressText
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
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

@Composable
fun ControlScreen(
    controller: DeviceController,
    permissions: BluetoothPermissionUi,
    soundPermissions: SoundPermissionUi,
    polling: Boolean = true,
) {
    val state = controller.state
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
            .padding(24.dp)
            .testTag("screen-control"),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Text("控制", style = MaterialTheme.typography.headlineMedium)

        if (!permissions.granted) {
            Card(modifier = Modifier.fillMaxWidth().testTag("permission-explanation")) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text("蓝牙权限说明", style = MaterialTheme.typography.titleMedium)
                    Text(BlePermissions.EXPLANATION, style = MaterialTheme.typography.bodyMedium)
                    Button(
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
            Card(modifier = Modifier.fillMaxWidth().testTag("bluetooth-disabled")) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text("蓝牙未开启", style = MaterialTheme.typography.titleMedium)
                    Text("请开启蓝牙后扫描并连接设备。", style = MaterialTheme.typography.bodyMedium)
                    Button(
                        modifier = Modifier.testTag("enable-bluetooth"),
                        onClick = permissions::enableBluetooth,
                    ) {
                        Text("开启蓝牙")
                    }
                }
            }
        }

        Card(modifier = Modifier.fillMaxWidth()) {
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
                    when {
                        state.selectedAddress.isNullOrBlank() -> "尚未选择设备"
                        state.connected -> "当前设备：${state.selectedName}（${state.selectedAddress}）"
                        else -> "上次选择：${state.selectedName}（${state.selectedAddress}）"
                    },
                    style = MaterialTheme.typography.bodySmall,
                )
                Text("设备类型", style = MaterialTheme.typography.labelLarge)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(
                        selected = state.deviceKind == "tfrock",
                        onClick = { controller.selectDeviceKind("tfrock") },
                        label = { Text("TF-ROCK") },
                        modifier = Modifier.testTag("device-kind-tfrock"),
                    )
                }
                state.error?.let { message ->
                    Text(
                        message,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.testTag("connection-error"),
                    )
                }
                if (state.connected) {
                    Text(
                        "已连接，无需重复扫描。",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.testTag("connected-hint"),
                    )
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(
                        modifier = Modifier.weight(1f).testTag("scan-button"),
                        enabled = !state.scanning && permissions.bluetoothEnabled && state.phase != "connecting",
                        onClick = { controller.scan() },
                    ) {
                        Text(
                            when {
                                state.scanning -> "扫描中…"
                                state.connected -> "重新扫描"
                                else -> "扫描设备"
                            }
                        )
                    }
                    if (!state.connected) {
                        Button(
                            modifier = Modifier.weight(1f).testTag("connect-button"),
                            enabled = !state.selectedAddress.isNullOrBlank() && state.phase != "connecting",
                            onClick = { controller.connectSelected() },
                        ) {
                            Text("连接")
                        }
                    }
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
            }
        }

        Card(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text("手动强度", style = MaterialTheme.typography.titleMedium)
                Text(
                    "强度 ${state.intensity} / 100",
                    modifier = Modifier.testTag("intensity-value"),
                )
                Slider(
                    value = state.intensity.toFloat(),
                    onValueChange = { controller.setIntensity(it.roundToInt()) },
                    valueRange = 0f..100f,
                    enabled = state.connected,
                    modifier = Modifier.testTag("intensity-slider"),
                )
                Button(
                    modifier = Modifier.testTag("stop-button"),
                    enabled = state.connected,
                    onClick = { controller.stop() },
                ) {
                    Text("停止")
                }
                state.actionError?.let { message ->
                    Text(
                        message,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.testTag("action-error"),
                    )
                }
            }
        }

        Card(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text("预设模式", style = MaterialTheme.typography.titleMedium)
                Text(
                    "当前模式：${state.mode ?: "-"}",
                    modifier = Modifier.testTag("mode-value"),
                )
                (1..10).chunked(5).forEach { rowModes ->
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        rowModes.forEach { mode ->
                            OutlinedButton(
                                modifier = Modifier
                                    .weight(1f)
                                    .testTag("preset-$mode"),
                                enabled = state.connected,
                                onClick = { controller.setMode(mode) },
                            ) {
                                Text(mode.toString())
                            }
                        }
                    }
                }
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text("加热")
                    Switch(
                        checked = state.heating == true,
                        onCheckedChange = { controller.setHeat(it) },
                        enabled = state.connected,
                        modifier = Modifier.testTag("heat-switch"),
                    )
                    Text(
                        if (state.heating == true) "开" else "关",
                        modifier = Modifier.testTag("heat-value"),
                    )
                }
            }
        }

        Card(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text("波形序列", style = MaterialTheme.typography.titleMedium)
                var strengthText by remember { mutableStateOf("30") }
                var secondsText by remember { mutableStateOf("5") }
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
                Button(
                    modifier = Modifier.testTag("wave-add-step"),
                    onClick = {
                        controller.addWaveStep(
                            strengthText.toDoubleOrNull() ?: Double.NaN,
                            secondsText.toDoubleOrNull() ?: Double.NaN,
                        )
                    },
                ) {
                    Text("添加步骤")
                }
                if (state.waveSteps.isEmpty()) {
                    Text(
                        "尚未添加步骤",
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.testTag("wave-empty"),
                    )
                }
                state.waveSteps.forEachIndexed { index, step ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            "步骤 ${index + 1}：强度 ${step.strength.roundToInt()} · " +
                                "${formatWaveSeconds(step.seconds)}s",
                            modifier = Modifier
                                .weight(1f)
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
                    Button(
                        modifier = Modifier.testTag("wave-play-button"),
                        enabled = state.connected && state.waveSteps.isNotEmpty(),
                        onClick = { controller.playWave() },
                    ) {
                        Text("播放波形")
                    }
                    OutlinedButton(
                        modifier = Modifier.testTag("wave-stop-button"),
                        enabled = state.connected,
                        onClick = { controller.stopWave() },
                    ) {
                        Text("停止波形")
                    }
                }
                Text(
                    waveProgressText(state.wave),
                    modifier = Modifier.testTag("wave-progress"),
                )
            }
        }

        Card(modifier = Modifier.fillMaxWidth().testTag("sound-card")) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text("声音共鸣", style = MaterialTheme.typography.titleMedium)
                Text(
                    "使用系统音频采集（MediaProjection + AudioPlaybackCapture）驱动震动；" +
                        "每次开启都需要授权，不会自动改用麦克风。",
                    style = MaterialTheme.typography.bodySmall,
                )
                Button(
                    modifier = Modifier.testTag("sound-toggle"),
                    enabled = state.connected,
                    onClick = { controller.toggleSound(soundPermissions) },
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
}
