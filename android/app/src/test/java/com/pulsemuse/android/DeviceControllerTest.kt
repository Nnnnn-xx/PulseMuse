package com.pulsemuse.android

import com.pulsemuse.core.BleDevice
import com.pulsemuse.core.ControlSnapshot
import com.pulsemuse.core.SavedDevice
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DeviceControllerTest {
    @Test
    fun loadsLastSelectedDeviceFromConfig() {
        val coreBridge = FakeCoreBridge().apply {
            savedDevice = SavedDevice("AA:BB", "TF-ROCK")
        }
        val controller = testDeviceController(coreBridge = coreBridge)
        assertEquals("AA:BB", controller.state.selectedAddress)
        assertEquals("TF-ROCK", controller.state.selectedName)
    }

    @Test
    fun scanListsDevicesAndReportsEmptyResult() {
        val scanner = FakeBleScanner(
            listOf(BleDevice("AA:BB", "TF-ROCK", -40)),
        )
        val controller = testDeviceController(scanner = scanner)
        controller.scan()
        assertEquals(1, scanner.scanCalls)
        assertFalse(controller.state.scanning)
        assertEquals(1, controller.state.devices.size)
        assertNull(controller.state.scanError)

        scanner.devices = emptyList()
        controller.scan()
        assertNotNull(controller.state.scanError)
    }

    @Test
    fun selectAndConnectPersistsDeviceSelection() {
        val bridge = FakeDeviceControlBridge()
        val coreBridge = FakeCoreBridge()
        val controller = testDeviceController(bridge = bridge, coreBridge = coreBridge)
        val device = BleDevice("AA:BB", "TF-ROCK", -40)

        controller.select(device)
        controller.connectSelected()

        assertEquals(listOf<Pair<String?, String>>("AA:BB" to "TF-ROCK"), bridge.connectCalls)
        assertEquals("AA:BB", coreBridge.savedDevice.address)
        assertEquals("TF-ROCK", coreBridge.savedDevice.name)
    }

    @Test
    fun intensityIsClampedToZeroThroughOneHundred() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        controller.setIntensity(-5)
        controller.setIntensity(150)
        controller.setIntensity(60)
        assertEquals(listOf(0, 100, 60), bridge.intensities)
        assertEquals(60, controller.state.intensity)
    }

    @Test
    fun stopDelegatesToControlBridge() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        controller.stop()
        assertEquals(1, bridge.stopCalls)
    }

    @Test
    fun refreshUpdatesConnectionStatusAndBattery() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        bridge.snapshotValue = ControlSnapshot(
            phase = "connected",
            error = null,
            battery = 77u,
            running = true,
            connected = true,
            selectedAddress = "AA:BB",
            selectedName = "TF-ROCK",
            soundOn = false,
            soundError = null,
            soundLevel = 0,
            soundDb = -120.0,
            soundRunning = false,
        )
        controller.refresh()
        assertTrue(controller.state.connected)
        assertEquals("connected", controller.state.phase)
        assertEquals(77, controller.state.battery)
        assertEquals(true, controller.state.running)
        assertEquals("AA:BB", controller.state.selectedAddress)
    }

    @Test
    fun enablingSoundRequestsConsentAndStartsCapture() {
        val bridge = FakeDeviceControlBridge()
        val soundCapture = FakeSoundCapturePlatform()
        val controller = testDeviceController(bridge = bridge, soundCapture = soundCapture)
        bridge.snapshotValue = connectedSnapshot()
        controller.refresh()
        val permissions = FakeSoundPermissionUi()

        controller.toggleSound(permissions)
        assertEquals(1, permissions.requestCalls)
        assertEquals(0, soundCapture.prepareCalls)
        assertEquals(emptyList<Boolean>(), bridge.soundStates)

        permissions.grant()

        assertEquals(1, soundCapture.prepareCalls)
        assertEquals(listOf(true), bridge.soundStates)
        assertTrue(controller.state.soundOn)
        assertNull(controller.state.soundError)
    }

    @Test
    fun deniedSoundConsentShowsClearErrorAndDoesNotStartCapture() {
        val bridge = FakeDeviceControlBridge()
        val soundCapture = FakeSoundCapturePlatform()
        val controller = testDeviceController(bridge = bridge, soundCapture = soundCapture)
        bridge.snapshotValue = connectedSnapshot()
        controller.refresh()
        val permissions = FakeSoundPermissionUi()

        controller.toggleSound(permissions)
        permissions.deny()

        assertEquals("未授权系统音频采集", controller.state.soundError)
        assertEquals(0, soundCapture.prepareCalls)
        assertEquals(emptyList<Boolean>(), bridge.soundStates)
        assertFalse(controller.state.soundOn)
    }

    @Test
    fun unavailableSoundCaptureShowsAdapterError() {
        val bridge = FakeDeviceControlBridge()
        val soundCapture = FakeSoundCapturePlatform(
            prepareResult = false,
            lastError = "系统音频采集不可用：无法初始化音频采集",
        )
        val controller = testDeviceController(bridge = bridge, soundCapture = soundCapture)
        bridge.snapshotValue = connectedSnapshot()
        controller.refresh()
        val permissions = FakeSoundPermissionUi()

        controller.toggleSound(permissions)
        permissions.grant()

        assertEquals("系统音频采集不可用：无法初始化音频采集", controller.state.soundError)
        assertEquals(emptyList<Boolean>(), bridge.soundStates)
        assertFalse(controller.state.soundOn)
    }

    @Test
    fun disablingSoundStopsCaptureAndReleasesProjection() {
        val bridge = FakeDeviceControlBridge()
        val soundCapture = FakeSoundCapturePlatform()
        val controller = testDeviceController(bridge = bridge, soundCapture = soundCapture)
        bridge.snapshotValue = connectedSnapshot()
        controller.refresh()
        val permissions = FakeSoundPermissionUi()
        controller.toggleSound(permissions)
        permissions.grant()

        controller.toggleSound(permissions)

        assertEquals(listOf(true, false), bridge.soundStates)
        assertEquals(1, soundCapture.releaseCalls)
        assertFalse(controller.state.soundOn)
    }

    @Test
    fun sensitivityIsClampedAndForwarded() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        controller.setSensitivity(-5)
        controller.setSensitivity(150)
        controller.setSensitivity(60)
        assertEquals(listOf(0.0, 100.0, 60.0), bridge.sensitivities)
        assertEquals(60, controller.state.sensitivity)
    }

    @Test
    fun refreshUpdatesSoundLevelAndCoreError() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        bridge.snapshotValue = connectedSnapshot().copy(
            soundOn = true,
            soundLevel = 25,
            soundDb = -18.0,
            soundRunning = true,
        )
        controller.refresh()
        assertTrue(controller.state.soundOn)
        assertEquals(25, controller.state.soundLevel)
        assertEquals(-18.0, controller.state.soundDb, 0.001)
        assertTrue(controller.state.soundRunning)

        bridge.snapshotValue = connectedSnapshot().copy(
            soundOn = false,
            soundError = "系统音频采集不可用",
        )
        controller.refresh()
        assertEquals("系统音频采集不可用", controller.state.soundError)
    }

    private fun connectedSnapshot() = ControlSnapshot(
        phase = "connected",
        error = null,
        battery = 80u,
        running = true,
        connected = true,
        selectedAddress = "AA:BB",
        selectedName = "TF-ROCK",
        soundOn = false,
        soundError = null,
        soundLevel = 0,
        soundDb = -120.0,
        soundRunning = false,
    )

    @Test
    fun connectFailureSurfacesActionError() {
        val bridge = FakeDeviceControlBridge().apply {
            failWith = IllegalStateException("连接失败")
        }
        val controller = testDeviceController(bridge = bridge)
        controller.select(BleDevice("AA:BB", "TF-ROCK", -40))
        controller.connectSelected()
        assertEquals("连接失败", controller.state.actionError)
    }
}
