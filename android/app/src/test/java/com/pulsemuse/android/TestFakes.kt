package com.pulsemuse.android

import com.pulsemuse.android.ble.BleScanner
import com.pulsemuse.android.core.CoreBridge
import com.pulsemuse.android.core.DeviceControlBridge
import com.pulsemuse.android.ui.BluetoothPermissionUi
import com.pulsemuse.core.BleDevice
import com.pulsemuse.core.ControlSnapshot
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
    ),
) : DeviceControlBridge {
    val intensities = mutableListOf<Int>()
    var stopCalls = 0
    val connectCalls = mutableListOf<Pair<String?, String>>()
    val modes = mutableListOf<Int>()
    val heats = mutableListOf<Boolean>()
    val waves = mutableListOf<Pair<List<WaveStepSpec>, Boolean>>()
    var stopWaveCalls = 0
    var shutdownCalls = 0
    var failWith: Exception? = null

    override fun snapshot(): ControlSnapshot = snapshotValue

    override fun setIntensity(percent: Int) {
        failWith?.let { throw it }
        intensities += percent
    }

    override fun stop() {
        failWith?.let { throw it }
        stopCalls++
    }

    override fun connectDevice(address: String?, name: String) {
        failWith?.let { throw it }
        connectCalls += address to name
    }

    override fun reconnect() {}

    override fun setMode(mode: Int) {
        failWith?.let { throw it }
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

    override fun shutdown() {
        shutdownCalls++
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
): DeviceController = DeviceController(
    bridge = bridge,
    scanner = scanner,
    coreBridge = coreBridge,
    scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined),
    ioDispatcher = Dispatchers.Unconfined,
)
