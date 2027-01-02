package com.pulsemuse.android

import android.content.Intent
import com.pulsemuse.android.ble.BleScanner
import com.pulsemuse.android.core.CoreBridge
import com.pulsemuse.android.core.DeviceControlBridge
import com.pulsemuse.android.sound.SoundCapturePlatform
import com.pulsemuse.android.ui.BluetoothPermissionUi
import com.pulsemuse.android.ui.SoundConsentResult
import com.pulsemuse.android.ui.SoundPermissionUi
import com.pulsemuse.core.BleCapabilities
import com.pulsemuse.core.BleDevice
import com.pulsemuse.core.ChannelLevels
import com.pulsemuse.core.ControlException
import com.pulsemuse.core.ControlSnapshot
import com.pulsemuse.core.DeviceSnapshot
import com.pulsemuse.core.ServiceSnapshot
import com.pulsemuse.core.WaveSnapshot
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob

class FakeDeviceControlBridge(
    var snapshotValue: ControlSnapshot = ControlSnapshot(
        phase = "disconnected",
        error = null,
        battery = null,
        running = null,
        intensity = null,
        connected = false,
        selectedAddress = null,
        selectedName = "TF-ROCK",
        mode = null,
        heating = null,
        wave = WaveSnapshot(
            active = false,
            looping = false,
            index = 0u,
            total = 0u,
            strength = 0.0,
            remaining = 0.0,
            elapsed = 0.0,
            duration = 0.0,
        ),
        soundOn = false,
        soundError = null,
        soundLevel = 0,
        soundDb = -120.0,
        soundRunning = false,
        aiControlled = false,
        interfaceControlled = false,
    ),
) : DeviceControlBridge {
    val intensities = mutableListOf<Int>()
    val levelCalls = mutableListOf<Triple<Int, Int, Int>>()
    var capabilitiesValue = BleCapabilities(
        vibration = true,
        stretch = false,
        vibrationChannels = 1u,
        presets = true,
        heat = true,
        wave = true,
        soundMapping = true,
    )
    var levelsValue = ChannelLevels(stretch = 0u, vibrationA = 0u, vibrationB = 0u)
    var waveLevelsValue = ChannelLevels(stretch = 0u, vibrationA = 0u, vibrationB = 0u)
    var deviceKindValue = "tfrock"
    var stopCalls = 0
    val connectCalls = mutableListOf<Pair<String?, String>>()
    val connectKinds = mutableListOf<String>()
    val deviceKinds = mutableListOf<String>()
    val modes = mutableListOf<Int>()
    val heats = mutableListOf<Boolean>()
    val waves = mutableListOf<Pair<List<WaveStepSpec>, Boolean>>()
    var stopWaveCalls = 0
    val soundStates = mutableListOf<Boolean>()
    val sensitivities = mutableListOf<Double>()
    var shutdownCalls = 0
    var failWith: Exception? = null
    var initServiceConfigPath: String? = null
    var serviceSnapshotCalls = 0
    var serviceValue = ServiceSnapshot(
        enabled = false,
        port = 8765,
        listen = "127.0.0.1",
        key = "ABCDEFGHIJKLMNOPQRSTUVWX",
        error = null,
        urls = emptyList(),
    )
    val serviceCalls = mutableListOf<ServiceCall>()
    var serviceSetHandler: (ServiceCall) -> ServiceSnapshot = { call ->
        val port = call.port ?: serviceValue.port
        serviceValue.copy(
            enabled = call.enabled,
            port = port,
            key = call.apiKey ?: serviceValue.key,
            listen = call.listen ?: serviceValue.listen,
            error = null,
            urls = if (call.enabled) listOf("http://127.0.0.1:$port") else emptyList(),
        )
    }

    override fun state(): DeviceSnapshot = DeviceSnapshot(
        snapshot = snapshotValue,
        capabilities = capabilitiesValue,
        levels = levelsValue,
        waveLevels = waveLevelsValue,
        deviceKind = deviceKindValue,
    )

    override fun setIntensity(percent: Int): Int {
        failWith?.let { throw it }
        val clamped = percent.coerceIn(0, 100)
        intensities += clamped
        if (snapshotValue.connected) {
            levelsValue = if (capabilitiesValue.stretch) {
                ChannelLevels(
                    stretch = clamped.toUByte(),
                    vibrationA = clamped.toUByte(),
                    vibrationB = clamped.toUByte(),
                )
            } else {
                ChannelLevels(
                    stretch = 0u,
                    vibrationA = clamped.toUByte(),
                    vibrationB = 0u,
                )
            }
        }
        return clamped
    }

    override fun setLevels(stretch: Int, vibrationA: Int, vibrationB: Int) {
        failWith?.let { throw it }
        val s = stretch.coerceIn(0, 100)
        val a = vibrationA.coerceIn(0, 100)
        val b = vibrationB.coerceIn(0, 100)
        levelCalls += Triple(s, a, b)
        levelsValue = ChannelLevels(s.toUByte(), a.toUByte(), b.toUByte())
    }

    override fun stop() {
        failWith?.let { throw it }
        stopCalls++
        if (snapshotValue.connected) {
            levelsValue = ChannelLevels(stretch = 0u, vibrationA = 0u, vibrationB = 0u)
        }
    }

    override fun connectDevice(address: String?, name: String, kind: String) {
        failWith?.let { throw it }
        connectCalls += address to name
        connectKinds += kind
    }

    override fun setDeviceKind(kind: String) {
        failWith?.let { throw it }
        deviceKinds += kind
        deviceKindValue = kind
        levelsValue = ChannelLevels(stretch = 0u, vibrationA = 0u, vibrationB = 0u)
        capabilitiesValue = if (kind == "afterkiss") {
            BleCapabilities(
                vibration = true,
                stretch = true,
                vibrationChannels = 2u,
                presets = false,
                heat = false,
                wave = true,
                soundMapping = true,
            )
        } else {
            BleCapabilities(
                vibration = true,
                stretch = false,
                vibrationChannels = 1u,
                presets = true,
                heat = true,
                wave = true,
                soundMapping = true,
            )
        }
    }

    override fun reconnect() {}

    var disconnectCalls = 0

    override fun disconnect() {
        failWith?.let { throw it }
        disconnectCalls++
        if (snapshotValue.connected) {
            levelsValue = ChannelLevels(stretch = 0u, vibrationA = 0u, vibrationB = 0u)
        }
    }

    override fun setMode(mode: Int) {
        failWith?.let { throw it }
        if (mode !in 1..10) throw ControlException.InvalidInput("模式必须是 1..10 的整数")
        modes += mode
    }

    override fun setHeat(on: Boolean) {
        failWith?.let { throw it }
        heats += on
    }

    override fun startWave(steps: List<WaveStepSpec>, loop: Boolean) {
        failWith?.let { throw it }
        waves += steps to loop
    }

    override fun stopWave() {
        failWith?.let { throw it }
        stopWaveCalls++
    }

    override fun setSound(on: Boolean) {
        failWith?.let { throw it }
        soundStates += on
    }

    override fun setSensitivity(value: Double): Double {
        failWith?.let { throw it }
        val clamped = value.coerceIn(0.0, 100.0)
        sensitivities += clamped
        return clamped
    }

    override fun initService(configPath: String): ServiceSnapshot {
        failWith?.let { throw it }
        initServiceConfigPath = configPath
        return serviceValue
    }

    override fun serviceSnapshot(): ServiceSnapshot {
        serviceSnapshotCalls++
        return serviceValue
    }

    override fun setService(
        enabled: Boolean,
        port: Int?,
        apiKey: String?,
        listen: String?,
    ): ServiceSnapshot {
        failWith?.let { throw it }
        val call = ServiceCall(enabled, port, apiKey, listen)
        serviceCalls += call
        val next = serviceSetHandler(call)
        serviceValue = next
        return next
    }

    override fun stopService(): ServiceSnapshot {
        failWith?.let { throw it }
        serviceValue = serviceValue.copy(enabled = false, error = null, urls = emptyList())
        return serviceValue
    }

    override fun shutdown() {
        shutdownCalls++
    }
}

data class ServiceCall(
    val enabled: Boolean,
    val port: Int?,
    val apiKey: String?,
    val listen: String?,
)

class FakeSoundCapturePlatform(
    var prepareResult: Boolean = true,
    override var lastError: String? = null,
) : SoundCapturePlatform {
    var prepareCalls = 0
    var releaseCalls = 0
    var lastResultCode: Int? = null
    var lastData: Intent? = null

    override fun prepare(resultCode: Int, data: Intent?): Boolean {
        prepareCalls++
        lastResultCode = resultCode
        lastData = data
        return prepareResult
    }

    override fun release() {
        releaseCalls++
    }
}

class FakeSoundPermissionUi : SoundPermissionUi {
    var requestCalls = 0
    var pending: ((SoundConsentResult) -> Unit)? = null

    override fun requestConsent(onResult: (SoundConsentResult) -> Unit) {
        requestCalls++
        pending = onResult
    }

    fun grant() {
        pending?.invoke(SoundConsentResult(android.app.Activity.RESULT_OK, Intent()))
    }

    fun deny() {
        pending?.invoke(SoundConsentResult(android.app.Activity.RESULT_CANCELED, null))
    }
}

class FakeBleScanner(var devices: List<BleDevice> = emptyList()) : BleScanner {
    var scanCalls = 0
    var failWith: Exception? = null

    override fun scanDevices(timeoutSecs: Long): List<BleDevice> {
        scanCalls++
        failWith?.let { throw it }
        return devices
    }
}

class FakeBluetoothPermissionUi(
    override var granted: Boolean = true,
    override var bluetoothEnabled: Boolean = true,
) : BluetoothPermissionUi {
    var requestCalls = 0
    var enableCalls = 0

    override fun requestPermissions() {
        requestCalls++
    }

    override fun enableBluetooth() {
        enableCalls++
    }
}

fun testDeviceController(
    bridge: DeviceControlBridge = FakeDeviceControlBridge(),
    scanner: BleScanner = FakeBleScanner(),
    coreBridge: CoreBridge = FakeCoreBridge(),
    soundCapture: SoundCapturePlatform = FakeSoundCapturePlatform(),
): DeviceController = DeviceController(
    bridge = bridge,
    scanner = scanner,
    coreBridge = coreBridge,
    soundCapture = soundCapture,
    scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined),
    ioDispatcher = Dispatchers.Unconfined,
)
