package com.pulsemuse.android.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.pulsemuse.android.DeviceController
import com.pulsemuse.android.ble.BlePermissions
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlin.math.roundToInt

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
                    Text("请开启蓝牙后扫描并连接 TF-ROCK。", style = MaterialTheme.typography.bodyMedium)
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
                    "当前设备：${state.selectedName}" +
                        (state.selectedAddress?.let { "（$it）" } ?: ""),
                    style = MaterialTheme.typography.bodySmall,
                )
                state.error?.let { message ->
                    Text(
                        message,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.testTag("connection-error"),
                    )
                }
                Button(
                    modifier = Modifier.testTag("scan-button"),
                    enabled = !state.scanning && permissions.bluetoothEnabled,
                    onClick = { controller.scan() },
                ) {
                    Text(if (state.scanning) "扫描中…" else "扫描设备")
                }
                state.scanError?.let { message ->
                    Text(
                        message,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.testTag("scan-error"),
                    )
                }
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
                Button(
                    modifier = Modifier.testTag("connect-button"),
                    enabled = !state.selectedAddress.isNullOrBlank() && !state.connected,
                    onClick = { controller.connectSelected() },
                ) {
                    Text(if (state.connected) "已连接" else "连接")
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
