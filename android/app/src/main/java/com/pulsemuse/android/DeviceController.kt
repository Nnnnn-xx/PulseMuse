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
import com.pulsemuse.android.ui.WaveHistory
import com.pulsemuse.core.BleDevice
import com.pulsemuse.core.BleException
import com.pulsemuse.core.ControlException
import com.pulsemuse.core.ServiceSnapshot
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.math.roundToInt

private const val MAX_WAVE_STEP_SECONDS = 3600.0

data class WaveStepSpec(
    val strength: Double,
    val seconds: Double,
    val stretch: Double = 0.0,
    val vibrationB: Double = 0.0,
)

/** 当前设备能力，由 Rust 核心按选中的设备类型给出。 */
data class DeviceCaps(
    val vibration: Boolean = true,
    val stretch: Boolean = false,
    val vibrationChannels: Int = 1,
    val presets: Boolean = true,
    val heat: Boolean = true,
    val wave: Boolean = true,
    val soundMapping: Boolean = true,
)

data class WaveProgress(
    val active: Boolean = false,
    val looping: Boolean = false,
    val index: Int = 0,
    val total: Int = 0,
    val strength: Double = 0.0,
    val remaining: Double = 0.0,
    val elapsed: Double = 0.0,
    val duration: Double = 0.0,
    val stretch: Double = 0.0,
    val vibrationA: Double = 0.0,
    val vibrationB: Double = 0.0,
)

fun formatWaveSeconds(seconds: Double): String {
    val tenths = (seconds.coerceAtLeast(0.0) * 10).roundToInt()
    return "${tenths / 10}.${tenths % 10}"
}

/** Loop waves show accumulated elapsed time and `∞`; one-shot waves show elapsed / total. */
fun waveProgressText(wave: WaveProgress): String {
    if (!wave.active) return "未播放"
    val total = if (wave.looping) "∞" else "${formatWaveSeconds(wave.duration)}s"
    return "第 ${wave.index}/${wave.total} 步 · 强度 ${wave.strength.roundToInt()} · " +
        "已过 ${formatWaveSeconds(wave.elapsed)}s / $total"
}

data class ServiceUiState(
    val initialized: Boolean = false,
    val enabled: Boolean = false,
    val port: Int = 8765,
    val listen: String = "127.0.0.1",
    val key: String = "",
    val error: String? = null,
    val urls: List<String> = emptyList(),
)

private fun ServiceSnapshot.toUi(): ServiceUiState = ServiceUiState(
    initialized = true,
    enabled = enabled,
    port = port,
    listen = listen,
    key = key,
    error = error,
    urls = urls,
)

data class ControlUiState(
    val phase: String = "disconnected",
    val error: String? = null,
    val battery: Int? = null,
    val running: Boolean? = null,
    val connected: Boolean = false,
    val selectedAddress: String? = null,
    val selectedName: String = "TF-ROCK",
    val deviceKind: String = "tfrock",
    val deviceChosen: Boolean = false,
    val intensity: Int = 0,
    val stretchLevel: Int = 0,
    val vibrationALevel: Int = 0,
    val vibrationBLevel: Int = 0,
    val caps: DeviceCaps = DeviceCaps(),
    val scanning: Boolean = false,
    val devices: List<BleDevice> = emptyList(),
    val scanError: String? = null,
    val actionError: String? = null,
    val mode: Int? = null,
    val heating: Boolean? = null,
    val wave: WaveProgress = WaveProgress(),
    val waveSteps: List<WaveStepSpec> = emptyList(),
    val waveLoop: Boolean = false,
    val soundOn: Boolean = false,
    val soundError: String? = null,
    val soundLevel: Int = 0,
    val soundDb: Double = -120.0,
    val soundRunning: Boolean = false,
    val sensitivity: Int = 50,
    val aiControlled: Boolean = false,
    val interfaceControlled: Boolean = false,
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

    /** 控制页与 AI 页共用的 30 秒波形历史，切换页签不中断。 */
    val waveHistory = WaveHistory()

    var disconnectNotice by mutableStateOf<String?>(null)
        private set

    var service by mutableStateOf(ServiceUiState())
        private set

    var serviceBusy by mutableStateOf(false)
        private set

    var servicePortText by mutableStateOf("8765")
        private set

    @Volatile
    private var closed = false

    var serviceListenChoice by mutableStateOf("127.0.0.1")
        private set

    var serviceKeyText by mutableStateOf("")
        private set

    private var serviceInitialized = false
    private var wasConnected = false
    private var suppressedDropError: String? = null

    init {
        // 核心会从 config.json 恢复上次设备类型，这里同步到 UI，避免重启后芯片/能力不一致。
        runCatching { bridge.state().deviceKind }.getOrNull()
            ?.takeIf { it == "tfrock" || it == "afterkiss" }
            ?.let { kind ->
                state = state.copy(
                    deviceKind = kind,
                    selectedName = if (kind == "afterkiss") "AfterKiss" else "TF-ROCK",
                )
            }
        refresh()
    }

    fun clearDisconnectNotice() {
        disconnectNotice = null
    }

    fun initService() {
        if (serviceInitialized) return
        try {
            val snapshot = bridge.initService(coreBridge.configPath())
            service = snapshot.toUi()
            servicePortText = snapshot.port.toString()
            serviceListenChoice = if (snapshot.listen == "0.0.0.0") "0.0.0.0" else "127.0.0.1"
            serviceKeyText = snapshot.key
            serviceInitialized = true
        } catch (e: Exception) {
            service = service.copy(error = errorMessage(e, "读取接口服务配置失败"))
        }
    }

    fun updateServicePort(value: String) {
        servicePortText = value
        clearServiceError()
    }

    fun updateServiceListen(value: String) {
        serviceListenChoice = if (value == "0.0.0.0") "0.0.0.0" else "127.0.0.1"
        clearServiceError()
    }

    fun updateServiceKey(value: String) {
        serviceKeyText = value
        clearServiceError()
    }

    private fun clearServiceError() {
        if (service.error != null) service = service.copy(error = null)
    }

    fun setService(enabled: Boolean, port: Int?, apiKey: String?, listen: String?) {
        if (serviceBusy) return
        serviceBusy = true
        service = service.copy(error = null)
        scope.launch {
            val next = try {
                withContext(ioDispatcher) { bridge.setService(enabled, port, apiKey, listen).toUi() }
            } catch (e: Exception) {
                service.copy(error = errorMessage(e, "操作接口服务失败"))
            }
            service = next
            if (next.enabled && next.error == null) {
                servicePortText = next.port.toString()
                serviceListenChoice = if (next.listen == "0.0.0.0") "0.0.0.0" else "127.0.0.1"
                serviceKeyText = next.key
            }
            serviceBusy = false
        }
    }

    fun refresh() {
        try {
            // 一次 FFI 调用取完整状态，避免能力/级别与快照来自不同时刻。
            val deviceState = bridge.state()
            val snapshot = deviceState.snapshot
            val capsSnapshot = deviceState.capabilities
            val levels = deviceState.levels
            val waveLevels = deviceState.waveLevels
            var next = state.copy(
                phase = snapshot.phase,
                error = snapshot.error,
                battery = snapshot.battery?.toInt(),
                running = snapshot.running,
                intensity = snapshot.intensity?.toInt() ?: state.intensity,
                stretchLevel = levels.stretch.toInt(),
                vibrationALevel = levels.vibrationA.toInt(),
                vibrationBLevel = levels.vibrationB.toInt(),
                caps = DeviceCaps(
                    vibration = capsSnapshot.vibration,
                    stretch = capsSnapshot.stretch,
                    vibrationChannels = capsSnapshot.vibrationChannels.toInt(),
                    presets = capsSnapshot.presets,
                    heat = capsSnapshot.heat,
                    wave = capsSnapshot.wave,
                    soundMapping = capsSnapshot.soundMapping,
                ),
                connected = snapshot.connected,
                selectedAddress = if (snapshot.connected) {
                    snapshot.selectedAddress ?: state.selectedAddress
                } else {
                    state.selectedAddress
                },
                selectedName = if (snapshot.connected) snapshot.selectedName else state.selectedName,
                mode = snapshot.mode?.toInt(),
                heating = snapshot.heating ?: state.heating,
                wave = WaveProgress(
                    active = snapshot.wave.active,
                    looping = snapshot.wave.looping,
                    index = snapshot.wave.index.toInt(),
                    total = snapshot.wave.total.toInt(),
                    strength = snapshot.wave.strength,
                    remaining = snapshot.wave.remaining,
                    elapsed = snapshot.wave.elapsed,
                    duration = snapshot.wave.duration,
                    stretch = waveLevels.stretch.toDouble(),
                    vibrationA = waveLevels.vibrationA.toDouble(),
                    vibrationB = waveLevels.vibrationB.toDouble(),
                ),
                soundOn = snapshot.soundOn,
                soundError = snapshot.soundError
                    ?: if (snapshot.soundOn) null else state.soundError,
                soundLevel = snapshot.soundLevel,
                soundDb = snapshot.soundDb,
                soundRunning = snapshot.soundRunning,
                aiControlled = snapshot.aiControlled,
                interfaceControlled = snapshot.interfaceControlled,
            )
            if (wasConnected && !next.connected && next.error != null) {
                disconnectNotice = "设备连接已断开，请重新连接"
                suppressedDropError = next.error
            }
            if (suppressedDropError != null) {
                if (next.error == suppressedDropError) {
                    next = next.copy(error = null)
                    if (next.connected || next.phase == "connecting") suppressedDropError = null
                } else {
                    suppressedDropError = null
                }
            }
            wasConnected = next.connected
            state = next
            if (serviceInitialized) {
                service = bridge.serviceSnapshot().toUi()
            }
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
            deviceChosen = true,
            actionError = null,
        )
    }

    fun selectDeviceKind(kind: String) {
        if (state.connected || state.phase == "connecting") {
            state = state.copy(actionError = "请先断开设备再切换设备类型")
            return
        }
        val changed = state.deviceKind != kind
        state = if (changed) {
            state.copy(
                deviceKind = kind,
                selectedAddress = null,
                selectedName = if (kind == "afterkiss") "AfterKiss" else "TF-ROCK",
                deviceChosen = false,
                devices = emptyList(),
                scanError = null,
                actionError = null,
            )
        } else {
            state.copy(actionError = null)
        }
        try {
            // 即使芯片已是同一类型也调用核心，纠正可能的 UI/核心不一致。
            bridge.setDeviceKind(kind)
            // 未连接也刷新核心能力，让下方控制区立即切换为对应设备的布局。
            refresh()
        } catch (e: Exception) {
            state = state.copy(actionError = errorMessage(e, "切换设备类型失败"))
        }
    }

    fun connectSelected() {
        val address = state.selectedAddress
        val name = state.selectedName
        val kind = state.deviceKind
        if (address.isNullOrBlank()) {
            state = state.copy(actionError = "请先选择设备")
            return
        }
        state = state.copy(actionError = null)
        try {
            bridge.connectDevice(address, name, kind)
            runCatching { coreBridge.saveDeviceSelection(address, name, kind) }
            state = state.copy(devices = emptyList(), scanError = null)
            refresh()
        } catch (e: Exception) {
            state = state.copy(actionError = errorMessage(e, "连接失败"))
        }
    }

    fun connect(device: BleDevice) {
        select(device)
        connectSelected()
    }

    fun setIntensity(percent: Int) {
        try {
            val applied = bridge.setIntensity(percent)
            val levels = if (state.caps.stretch) {
                Triple(applied, applied, applied)
            } else {
                Triple(0, applied, 0)
            }
            state = state.copy(
                intensity = applied,
                stretchLevel = levels.first,
                vibrationALevel = levels.second,
                vibrationBLevel = levels.third,
                actionError = null,
                running = if (state.connected) applied > 0 else state.running,
            )
        } catch (e: Exception) {
            state = state.copy(actionError = errorMessage(e, "设置强度失败"))
        }
    }

    /** 恒定模式三通道强度：伸缩 / 震动1 / 震动2，均为 0..100 百分比。 */
    fun setLevels(stretch: Int, vibrationA: Int, vibrationB: Int) {
        val s = stretch.coerceIn(0, 100)
        val a = vibrationA.coerceIn(0, 100)
        val b = vibrationB.coerceIn(0, 100)
        try {
            bridge.setLevels(s, a, b)
            val max = if (state.caps.stretch) maxOf(s, a, b) else a
            state = state.copy(
                stretchLevel = s,
                vibrationALevel = a,
                vibrationBLevel = b,
                intensity = max,
                actionError = null,
                running = if (state.connected) max > 0 else state.running,
            )
        } catch (e: Exception) {
            state = state.copy(actionError = errorMessage(e, "设置强度失败"))
        }
    }

     fun stop() {
         state = state.copy(
             actionError = null,
             running = false,
             stretchLevel = 0,
             vibrationALevel = 0,
             vibrationBLevel = 0,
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

    fun disconnect() {
        state = state.copy(actionError = null)
        try {
            bridge.disconnect()
            soundCapture.release()
        } catch (e: Exception) {
            state = state.copy(actionError = errorMessage(e, "断开连接失败"))
        }
        refresh()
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
        if (closed) return
        if (result.resultCode != Activity.RESULT_OK || result.data == null) {
            state = state.copy(soundError = "未授权系统音频采集")
            return
        }
        scope.launch {
            val prepared = withContext(NonCancellable + ioDispatcher) {
                val ok = soundCapture.prepare(result.resultCode, result.data)
                if (closed) {
                    soundCapture.release()
                    false
                } else {
                    ok
                }
            }
            if (closed) return@launch
            if (!prepared) {
                state = state.copy(
                    soundError = soundCapture.lastError ?: "系统音频采集不可用",
                )
                return@launch
            }
            try {
                if (closed) {
                    withContext(NonCancellable + ioDispatcher) { soundCapture.release() }
                    return@launch
                }
                bridge.setSound(true)
                if (closed) {
                    withContext(NonCancellable + ioDispatcher) { soundCapture.release() }
                    return@launch
                }
                state = state.copy(soundOn = true, soundError = null)
            } catch (e: Exception) {
                withContext(NonCancellable + ioDispatcher) { soundCapture.release() }
                if (!closed) {
                    state = state.copy(soundError = errorMessage(e, "开启声音共鸣失败"))
                }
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
        try {
            val applied = bridge.setSensitivity(percent.toDouble())
            state = state.copy(sensitivity = applied.toInt())
        } catch (e: Exception) {
            state = state.copy(soundError = errorMessage(e, "设置敏感度失败"))
        }
    }

    fun setMode(mode: Int) {
        state = state.copy(actionError = null)
        try {
            bridge.setMode(mode)
            state = state.copy(
                mode = mode,
                intensity = 0,
                stretchLevel = 0,
                vibrationALevel = 0,
                vibrationBLevel = 0,
            )
        } catch (e: Exception) {
            state = state.copy(actionError = errorMessage(e, "设置模式失败"))
        }
    }

    fun setHeat(on: Boolean) {
        state = state.copy(actionError = null)
        try {
            bridge.setHeat(on)
            state = state.copy(heating = on)
        } catch (e: Exception) {
            state = state.copy(actionError = errorMessage(e, "设置加热失败"))
        }
    }

    fun addWaveStep(strength: Double, seconds: Double, stretch: Double = 0.0, vibrationB: Double = 0.0) {
        if (!stretch.isFinite() || stretch !in 0.0..100.0) {
            state = state.copy(actionError = "伸缩强度必须在 0–100 之间")
            return
        }
        if (!strength.isFinite() || strength !in 0.0..100.0) {
            state = state.copy(actionError = "强度必须在 0–100 之间")
            return
        }
        if (!vibrationB.isFinite() || vibrationB !in 0.0..100.0) {
            state = state.copy(actionError = "震动2强度必须在 0–100 之间")
            return
        }
        if (!seconds.isFinite() || seconds <= 0.0) {
            state = state.copy(actionError = "时长必须大于 0 秒")
            return
        }
        if (seconds > MAX_WAVE_STEP_SECONDS) {
            state = state.copy(actionError = "单个步骤时长不能超过 3600 秒")
            return
        }
        state = state.copy(
            waveSteps = state.waveSteps + WaveStepSpec(strength, seconds, stretch, vibrationB),
            actionError = null,
        )
    }

    fun removeWaveStep(index: Int) {
        if (index !in state.waveSteps.indices) return
        state = state.copy(
            waveSteps = state.waveSteps.filterIndexed { i, _ -> i != index },
            actionError = null,
        )
    }

    fun setWaveLoop(loop: Boolean) {
        state = state.copy(waveLoop = loop)
    }

    fun playWave() {
        if (!state.connected) {
            state = state.copy(actionError = "请先连接设备")
            return
        }
        if (state.waveSteps.isEmpty()) {
            state = state.copy(actionError = "请先添加波形步骤")
            return
        }
        state = state.copy(actionError = null)
        try {
            bridge.startWave(state.waveSteps, state.waveLoop)
        } catch (e: Exception) {
            state = state.copy(actionError = errorMessage(e, "播放波形失败"))
        }
    }

    fun stopWave() {
        state = state.copy(actionError = null)
        try {
            bridge.stopWave()
        } catch (e: Exception) {
            state = state.copy(actionError = errorMessage(e, "停止波形失败"))
        }
    }

    fun statusSummary(): String {
        refresh()
        val current = state
        if (!current.connected) return "未连接"
        val battery = current.battery?.let { " · 电量 $it%" } ?: ""
        if (current.running != true && !current.wave.active) {
            return "${current.selectedName} · 待机中$battery"
        }
        val wave = if (current.wave.active) {
            " · ${waveProgressText(current.wave)} · 强度 ${current.intensity} / 100"
        } else {
            " · 强度 ${current.intensity} / 100"
        }
        return "${current.selectedName}$wave$battery"
    }

    fun shutdown() {
        if (closed) return
        closed = true
        scope.cancel()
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
