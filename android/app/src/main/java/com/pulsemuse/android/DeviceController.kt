package com.pulsemuse.android

import android.app.Activity
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.pulsemuse.android.ble.BleScanner
import com.pulsemuse.android.core.CoreBridge
import com.pulsemuse.android.core.DeviceControlBridge
import com.pulsemuse.android.sound.SoundCapturePlatform
import com.pulsemuse.android.ui.SoundConsentResult
import com.pulsemuse.android.ui.SoundPermissionUi
import com.pulsemuse.core.BleDevice
import com.pulsemuse.core.BleException
import com.pulsemuse.core.ControlException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

data class ControlUiState(
    val phase: String = "disconnected",
    val error: String? = null,
    val battery: Int? = null,
    val running: Boolean? = null,
    val connected: Boolean = false,
    val selectedAddress: String? = null,
    val selectedName: String = "TF-ROCK",
    val intensity: Int = 0,
    val scanning: Boolean = false,
    val devices: List<BleDevice> = emptyList(),
    val scanError: String? = null,
    val actionError: String? = null,
    val soundOn: Boolean = false,
    val soundError: String? = null,
    val soundLevel: Int = 0,
    val soundDb: Double = -120.0,
    val soundRunning: Boolean = false,
    val sensitivity: Int = 50,
)

/** Compose state holder for BLE scan/select/connect, manual intensity and stop. */
class DeviceController(
    private val bridge: DeviceControlBridge,
    private val scanner: BleScanner,
    private val coreBridge: CoreBridge,
    private val soundCapture: SoundCapturePlatform,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate),
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
) {
    var state by mutableStateOf(ControlUiState())
        private set

    init {
        runCatching { coreBridge.readDeviceSelection() }.getOrNull()?.let { saved ->
            state = state.copy(
                selectedAddress = saved.address,
                selectedName = saved.name,
            )
        }
        refresh()
    }

    fun refresh() {
        try {
            val snapshot = bridge.snapshot()
            state = state.copy(
                phase = snapshot.phase,
                error = snapshot.error,
                battery = snapshot.battery?.toInt(),
                running = snapshot.running,
                 connected = snapshot.connected,
                 selectedAddress = snapshot.selectedAddress ?: state.selectedAddress,
                 selectedName = snapshot.selectedName,
                 soundOn = snapshot.soundOn,
                 soundError = snapshot.soundError
                     ?: if (snapshot.soundOn) null else state.soundError,
                 soundLevel = snapshot.soundLevel,
                 soundDb = snapshot.soundDb,
                 soundRunning = snapshot.soundRunning,
             )
        } catch (e: Exception) {
            state = state.copy(actionError = errorMessage(e, "读取设备状态失败"))
        }
    }

    fun scan(timeoutSecs: Long = 10) {
        if (state.scanning) return
        state = state.copy(scanning = true, scanError = null, actionError = null)
        scope.launch {
            val result = runCatching {
                withContext(ioDispatcher) { scanner.scanDevices(timeoutSecs) }
            }
            state = result.fold(
                onSuccess = { devices ->
                    state.copy(
                        scanning = false,
                        devices = devices,
                        scanError = if (devices.isEmpty()) "未发现设备" else null,
                    )
                },
                onFailure = { error ->
                    state.copy(scanning = false, scanError = errorMessage(error, "扫描失败"))
                },
            )
        }
    }

    fun select(device: BleDevice) {
        state = state.copy(
            selectedAddress = device.address,
            selectedName = device.name,
            actionError = null,
        )
    }

    fun connectSelected() {
        val address = state.selectedAddress
        val name = state.selectedName
        if (address.isNullOrBlank()) {
            state = state.copy(actionError = "请先选择设备")
            return
        }
        state = state.copy(actionError = null)
        try {
            bridge.connectDevice(address, name)
            runCatching { coreBridge.saveDeviceSelection(address, name) }
        } catch (e: Exception) {
            state = state.copy(actionError = errorMessage(e, "连接失败"))
        }
    }

    fun connect(device: BleDevice) {
        select(device)
        connectSelected()
    }

    fun setIntensity(percent: Int) {
        val clamped = percent.coerceIn(0, 100)
        state = state.copy(
            intensity = clamped,
            actionError = null,
            running = if (state.connected) clamped > 0 else state.running,
        )
        try {
            bridge.setIntensity(clamped)
        } catch (e: Exception) {
            state = state.copy(actionError = errorMessage(e, "设置强度失败"))
        }
    }

     fun stop() {
         state = state.copy(
             actionError = null,
             running = false,
             soundOn = false,
             soundRunning = false,
             soundLevel = 0,
         )
         try {
             bridge.stop()
         } catch (e: Exception) {
             state = state.copy(actionError = errorMessage(e, "停止失败"))
         }
         soundCapture.release()
     }

    /** Toggle sound resonance; enabling always asks for MediaProjection consent. */
    fun toggleSound(permission: SoundPermissionUi) {
        if (state.soundOn) {
            disableSound()
            return
        }
        if (!state.connected) {
            state = state.copy(soundError = "请先连接设备")
            return
        }
        state = state.copy(soundError = null)
        permission.requestConsent { result -> onSoundConsent(result) }
    }

    fun onSoundConsent(result: SoundConsentResult) {
        if (result.resultCode != Activity.RESULT_OK || result.data == null) {
            state = state.copy(soundError = "未授权系统音频采集")
            return
        }
        scope.launch {
            val prepared = withContext(ioDispatcher) {
                soundCapture.prepare(result.resultCode, result.data)
            }
            if (!prepared) {
                state = state.copy(
                    soundError = soundCapture.lastError ?: "系统音频采集不可用",
                )
                return@launch
            }
            try {
                bridge.setSound(true)
                state = state.copy(soundOn = true, soundError = null)
            } catch (e: Exception) {
                withContext(ioDispatcher) { soundCapture.release() }
                state = state.copy(soundError = errorMessage(e, "开启声音共鸣失败"))
            }
        }
    }

    fun disableSound() {
        try {
            bridge.setSound(false)
        } catch (e: Exception) {
            state = state.copy(soundError = errorMessage(e, "关闭声音共鸣失败"))
        }
        soundCapture.release()
        state = state.copy(
            soundOn = false,
            soundError = null,
            soundLevel = 0,
            soundRunning = false,
        )
    }

    fun setSensitivity(percent: Int) {
        val clamped = percent.coerceIn(0, 100)
        state = state.copy(sensitivity = clamped)
        try {
            bridge.setSensitivity(clamped.toDouble())
        } catch (e: Exception) {
            state = state.copy(soundError = errorMessage(e, "设置敏感度失败"))
        }
    }

    fun statusSummary(): String {
        refresh()
        val current = state
        if (!current.connected) return "未连接"
        val vibration = if (current.running == true) "震动中" else "已连接"
        return "${current.selectedName} · $vibration · 强度 ${current.intensity} / 100"
    }

     fun shutdown() {
         bridge.shutdown()
         soundCapture.release()
     }

    private fun errorMessage(error: Throwable, fallback: String): String = when (error) {
        is BleException.PermissionDenied -> "缺少蓝牙权限"
        is BleException.BluetoothUnavailable -> "蓝牙未开启或不可用"
        is BleException.NotFound -> "未找到设备；请确认设备已开机并靠近手机后重试"
        is BleException.ConnectFailed -> "连接设备失败：${error.v1}"
        is BleException.GattFailed -> "GATT 操作失败：${error.v1}"
        is BleException.Io -> error.v1
        is ControlException.InvalidInput -> error.v1
        is ControlException.Failed -> error.v1
        else -> error.message?.takeIf { it.isNotBlank() } ?: fallback
    }
}
