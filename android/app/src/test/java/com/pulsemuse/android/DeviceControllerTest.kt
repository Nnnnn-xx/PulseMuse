package com.pulsemuse.android

import com.pulsemuse.core.BleDevice
import com.pulsemuse.core.ControlSnapshot
import com.pulsemuse.core.SavedDevice
import com.pulsemuse.core.WaveSnapshot
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DeviceControllerTest {
    @Test
    fun doesNotRestoreLastSelectedDeviceFromConfig() {
        val coreBridge = FakeCoreBridge().apply {
            savedDevice = SavedDevice("AA:BB", "TF-ROCK", "tfrock")
        }
        val controller = testDeviceController(coreBridge = coreBridge)
        assertNull(controller.state.selectedAddress)
        assertFalse(controller.state.deviceChosen)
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
            intensity = 55u,
            connected = true,
            selectedAddress = "AA:BB",
            selectedName = "TF-ROCK",
            mode = 4u,
            heating = true,
            wave = WaveSnapshot(
                active = true,
                looping = true,
                index = 2u,
                total = 3u,
                strength = 50.0,
                remaining = 4.0,
                elapsed = 12.5,
                duration = 15.0,
            ),
            soundOn = false,
            soundError = null,
            soundLevel = 0,
            soundDb = -120.0,
            soundRunning = false,
            aiControlled = false,
            interfaceControlled = false,
        )
        controller.refresh()
        assertTrue(controller.state.connected)
        assertEquals("connected", controller.state.phase)
        assertEquals(77, controller.state.battery)
        assertEquals(true, controller.state.running)
        assertEquals(55, controller.state.intensity)
        assertEquals("AA:BB", controller.state.selectedAddress)
        assertEquals(4, controller.state.mode)
        assertEquals(true, controller.state.heating)
        assertTrue(controller.state.wave.active)
        assertTrue(controller.state.wave.looping)
        assertEquals(2, controller.state.wave.index)
        assertEquals(3, controller.state.wave.total)
        assertEquals(50.0, controller.state.wave.strength, 0.0)
        assertEquals(12.5, controller.state.wave.elapsed, 0.0)
        assertEquals(15.0, controller.state.wave.duration, 0.0)

        bridge.snapshotValue = bridge.snapshotValue.copy(
            aiControlled = false,
            interfaceControlled = true,
        )
        controller.refresh()
        assertTrue(controller.state.interfaceControlled)
        assertEquals(false, controller.state.aiControlled)
    }

    @Test
    fun addAndRemoveWaveStepsValidatesInput() {
        val controller = testDeviceController()
        controller.addWaveStep(30.0, 5.0)
        controller.addWaveStep(50.0, 10.0)
        assertEquals(
            listOf(WaveStepSpec(30.0, 5.0), WaveStepSpec(50.0, 10.0)),
            controller.state.waveSteps,
        )

        controller.addWaveStep(101.0, 5.0)
        controller.addWaveStep(30.0, 0.0)
        controller.addWaveStep(Double.NaN, 5.0)
        assertEquals(2, controller.state.waveSteps.size)
        assertNotNull(controller.state.actionError)

        controller.removeWaveStep(0)
        assertEquals(listOf(WaveStepSpec(50.0, 10.0)), controller.state.waveSteps)
        controller.removeWaveStep(5)
        assertEquals(1, controller.state.waveSteps.size)
    }

    @Test
    fun playAndStopWaveDelegateStepsAndLoopFlag() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        controller.addWaveStep(30.0, 5.0)
        controller.addWaveStep(50.0, 10.0)
        controller.setWaveLoop(true)

        controller.playWave()
        assertTrue(bridge.waves.isEmpty())
        assertNotNull(controller.state.actionError)

        bridge.snapshotValue = bridge.snapshotValue.copy(connected = true, phase = "connected")
        controller.refresh()
        controller.playWave()
        assertEquals(
            listOf(
                listOf(WaveStepSpec(30.0, 5.0), WaveStepSpec(50.0, 10.0)) to true,
            ),
            bridge.waves,
        )

        controller.stopWave()
        assertEquals(1, bridge.stopWaveCalls)
    }

    @Test
    fun setModeAndHeatDelegateToControlBridge() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        controller.setMode(7)
        controller.setMode(0)
        controller.setHeat(true)
        assertEquals(listOf(7), bridge.modes)
        assertEquals(listOf(true), bridge.heats)
        assertEquals(7, controller.state.mode)
        assertEquals(true, controller.state.heating)
    }

    @Test
    fun waveProgressShowsInfinityForLoopAndElapsedOverTotalForOneShot() {
        val loop = WaveProgress(
            active = true,
            looping = true,
            index = 2,
            total = 3,
            strength = 50.0,
            elapsed = 12.5,
            duration = 15.0,
        )
        val loopText = waveProgressText(loop)
        assertTrue(loopText.contains("第 2/3 步"))
        assertTrue(loopText.contains("已过 12.5s / ∞"))

        val oneShot = loop.copy(looping = false, elapsed = 4.0)
        val oneShotText = waveProgressText(oneShot)
        assertTrue(oneShotText.contains("已过 4.0s / 15.0s"))
        assertEquals("未播放", waveProgressText(WaveProgress()))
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
    fun serviceStateLoadsAndRefreshesFromBridge() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)

        controller.initService()
        assertEquals("/data/user/0/com.pulsemuse.android/files/config.json", bridge.initServiceConfigPath)
        assertEquals(8765, controller.service.port)
        assertEquals("ABCDEFGHIJKLMNOPQRSTUVWX", controller.service.key)
        assertEquals(8765, controller.servicePortText.toInt())
        assertEquals("127.0.0.1", controller.serviceListenChoice)
        assertEquals("ABCDEFGHIJKLMNOPQRSTUVWX", controller.serviceKeyText)
        assertEquals(0, bridge.serviceSnapshotCalls)

        bridge.serviceValue = bridge.serviceValue.copy(
            enabled = true,
            port = 9000,
            listen = "0.0.0.0",
            urls = listOf("http://192.168.1.5:9000"),
        )
        controller.refresh()
        assertEquals(true, controller.service.enabled)
        assertEquals(9000, controller.service.port)
        assertEquals(listOf("http://192.168.1.5:9000"), controller.service.urls)
        assertEquals(1, bridge.serviceSnapshotCalls)
    }

    @Test
    fun serviceInitAndToggleErrorsSurface() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        bridge.failWith = IllegalStateException()
        controller.initService()
        assertEquals(false, controller.service.initialized)
        assertEquals(true, controller.service.error?.contains("读取接口服务配置失败"))

        bridge.failWith = null
        controller.initService()
        assertEquals(true, controller.service.initialized)

        bridge.failWith = IllegalStateException()
        controller.setService(true, 8765, "ABCDEFGHIJKLMNOPQRSTUVWX", "127.0.0.1")
        assertEquals(true, controller.service.error?.contains("操作接口服务失败"))
    }

    @Test
    fun unexpectedDisconnectRaisesNoticeUntilConsumed() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        bridge.snapshotValue = connectedSnapshot()
        controller.refresh()
        assertNull(controller.disconnectNotice)

        val dropped = connectedSnapshot().copy(
            phase = "disconnected",
            error = "连接断开（设备已断开）",
            connected = false,
            running = false,
        )
        bridge.snapshotValue = dropped
        controller.refresh()
        assertEquals("设备连接已断开，请重新连接", controller.disconnectNotice)
        assertNull(controller.state.error)

        controller.clearDisconnectNotice()
        assertNull(controller.disconnectNotice)
        controller.refresh()
        assertNull(controller.disconnectNotice)
        assertNull(controller.state.error)
    }

    @Test
    fun manualDisconnectDoesNotRaiseNotice() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        bridge.snapshotValue = connectedSnapshot()
        controller.refresh()

        bridge.snapshotValue = connectedSnapshot().copy(
            phase = "disconnected",
            error = null,
            connected = false,
            running = false,
        )
        controller.disconnect()
        assertEquals(1, bridge.disconnectCalls)
        assertNull(controller.disconnectNotice)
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
        intensity = 40u,
        connected = true,
        selectedAddress = "AA:BB",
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
