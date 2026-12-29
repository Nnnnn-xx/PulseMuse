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
        )
        controller.refresh()
        assertTrue(controller.state.connected)
        assertEquals("connected", controller.state.phase)
        assertEquals(77, controller.state.battery)
        assertEquals(true, controller.state.running)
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
