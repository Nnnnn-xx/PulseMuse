package com.pulsemuse.android

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeRight
import com.pulsemuse.android.ui.ControlScreen
import com.pulsemuse.core.BleDevice
import com.pulsemuse.core.ControlSnapshot
import com.pulsemuse.core.WaveSnapshot
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ControlScreenTest {
    @get:Rule
    val composeRule = createComposeRule()

    @Test
    fun permissionExplanationAppearsBeforeScanAndRequestsPermissions() {
        val permissions = FakeBluetoothPermissionUi(granted = false)
        val controller = testDeviceController()
        composeRule.setContent {
            ControlScreen(controller, permissions, FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithTag("permission-explanation").assertIsDisplayed()
        composeRule.onNodeWithText("蓝牙权限说明").assertIsDisplayed()
        composeRule.onNodeWithTag("scan-button").assertDoesNotExist()
        composeRule.onNodeWithTag("request-permissions").performClick()
        assertEquals(1, permissions.requestCalls)
    }

    @Test
    fun bluetoothDisabledShowsEnableAction() {
        val permissions = FakeBluetoothPermissionUi(granted = true, bluetoothEnabled = false)
        val controller = testDeviceController()
        composeRule.setContent {
            ControlScreen(controller, permissions, FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithTag("bluetooth-disabled").assertIsDisplayed()
        composeRule.onNodeWithTag("enable-bluetooth").performClick()
        assertEquals(1, permissions.enableCalls)
    }

    @Test
    fun scanSelectAndConnectTfRock() {
        val bridge = FakeDeviceControlBridge()
        val scanner = FakeBleScanner(listOf(BleDevice("AA:BB", "TF-ROCK", -40)))
        val controller = testDeviceController(bridge = bridge, scanner = scanner)
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithTag("connect-button").performScrollTo().assertIsNotEnabled()
        composeRule.onNodeWithTag("scan-button").performClick()
        composeRule.onNodeWithTag("device-AA:BB").assertIsDisplayed()
        composeRule.onNodeWithTag("device-AA:BB").performClick()
        composeRule.onNodeWithTag("connect-button").performScrollTo().assertIsEnabled().performClick()

        assertEquals(listOf<Pair<String?, String>>("AA:BB" to "TF-ROCK"), bridge.connectCalls)
        assertEquals(listOf("tfrock"), bridge.connectKinds)
        composeRule.onNodeWithTag("device-AA:BB").assertDoesNotExist()
    }

    @Test
    fun connectedDeviceShowsIntensityAndStop() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        bridge.snapshotValue = ControlSnapshot(
            phase = "connected",
            error = null,
            battery = 80u,
            running = false,
            intensity = null,
            connected = true,
            selectedAddress = "AA:BB",
            selectedName = "TF-ROCK",
            mode = 2u,
            heating = false,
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
        )
        controller.refresh()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithText("状态：已连接 · 电量 80%").assertIsDisplayed()
        composeRule.onNodeWithTag("connected-hint").assertIsDisplayed()
        composeRule.onNodeWithTag("device-AA:BB").assertDoesNotExist()
        composeRule.onNodeWithTag("intensity-slider").performScrollTo().assertIsEnabled()
        composeRule.onNodeWithTag("apply-intensity").performScrollTo().assertIsEnabled()
        composeRule.onNodeWithText("启动").performScrollTo().assertIsDisplayed()
        composeRule.onNodeWithTag("stop-button").performScrollTo().assertIsNotEnabled()
        composeRule.onNodeWithTag("apply-intensity").performScrollTo().performClick()
        assertEquals(listOf(0), bridge.intensities)

        bridge.snapshotValue = bridge.snapshotValue.copy(running = true)
        controller.refresh()
        composeRule.onNodeWithTag("apply-intensity").performScrollTo().assertIsNotEnabled()
        composeRule.onNodeWithTag("stop-button").performScrollTo().assertIsEnabled().performClick()
        assertEquals(1, bridge.stopCalls)
    }

    @Test
    fun presetsHeatAndWaveControlsDriveBridgeAndShowProgress() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        bridge.snapshotValue = ControlSnapshot(
            phase = "connected",
            error = null,
            battery = 80u,
            running = false,
            intensity = null,
            connected = true,
            selectedAddress = "AA:BB",
            selectedName = "TF-ROCK",
            mode = 2u,
            heating = false,
            wave = WaveSnapshot(
                active = true,
                looping = true,
                index = 1u,
                total = 2u,
                strength = 30.0,
                remaining = 4.0,
                elapsed = 6.0,
                duration = 15.0,
            ),
            soundOn = false,
            soundError = null,
            soundLevel = 0,
            soundDb = -120.0,
            soundRunning = false,
        )
        controller.refresh()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithTag("preset-7").performScrollTo().performClick()
        assertEquals(listOf(7), bridge.modes)
        composeRule.onNodeWithTag("heat-switch").performScrollTo().performClick()
        assertEquals(listOf(true), bridge.heats)

        composeRule.onNodeWithTag("wave-add-step").performScrollTo().performClick()
        assertEquals(1, controller.state.waveSteps.size)
        composeRule.onNodeWithTag("wave-loop-switch").performScrollTo().performClick()
        composeRule.onNodeWithTag("wave-play-button").performScrollTo().performClick()
        assertEquals(1, bridge.waves.size)
        assertEquals(true, bridge.waves.first().second)

        composeRule.onNodeWithTag("wave-progress").performScrollTo().assertIsDisplayed()
        composeRule.onNodeWithText("第 1/2 步 · 强度 30 · 已过 6.0s / ∞", substring = true)
            .assertIsDisplayed()

        composeRule.onNodeWithTag("wave-remove-0").performScrollTo().performClick()
        assertEquals(0, controller.state.waveSteps.size)
        composeRule.onNodeWithTag("wave-stop-button").performScrollTo().performClick()
        assertEquals(1, bridge.stopWaveCalls)
    }

    @Test
    fun draggingIntensityWhileIdleDoesNotStartDevice() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        bridge.snapshotValue = ControlSnapshot(
            phase = "connected",
            error = null,
            battery = 80u,
            running = false,
            intensity = null,
            connected = true,
            selectedAddress = "AA:BB",
            selectedName = "TF-ROCK",
            mode = 2u,
            heating = false,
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
        )
        controller.refresh()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }
        composeRule.onNodeWithTag("intensity-slider").performScrollTo()
            .performTouchInput { swipeRight() }
        composeRule.waitForIdle()
        assertEquals(emptyList<Int>(), bridge.intensities)
        composeRule.onNodeWithTag("apply-intensity").performScrollTo().assertIsEnabled()
        composeRule.onNodeWithTag("stop-button").performScrollTo().assertIsNotEnabled()
    }

    @Test
    fun disconnectedDeviceDisablesIntensityAndStop() {
        val controller = testDeviceController()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithText("状态：未连接").assertIsDisplayed()
        composeRule.onNodeWithTag("intensity-slider").assertIsNotEnabled()
        composeRule.onNodeWithTag("stop-button").assertIsNotEnabled()
        composeRule.onNodeWithTag("sound-toggle").assertIsNotEnabled()
    }

    @Test
    fun soundToggleRequestsConsentAndShowsDeniedError() {
        val bridge = FakeDeviceControlBridge()
        val soundCapture = FakeSoundCapturePlatform()
        val controller = testDeviceController(bridge = bridge, soundCapture = soundCapture)
        bridge.snapshotValue = ControlSnapshot(
            phase = "connected",
            error = null,
            battery = 80u,
            running = true,
            intensity = null,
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
        )
        controller.refresh()
        val soundPermissions = FakeSoundPermissionUi()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), soundPermissions, polling = false)
        }

        composeRule.onNodeWithTag("sound-toggle").performScrollTo().performClick()
        assertEquals(1, soundPermissions.requestCalls)
        soundPermissions.deny()
        composeRule.onNodeWithTag("sound-error").performScrollTo().assertIsDisplayed()
        composeRule.onNodeWithText("未授权系统音频采集").assertIsDisplayed()
        assertEquals(0, soundCapture.prepareCalls)
        assertEquals(emptyList<Boolean>(), bridge.soundStates)
    }

    @Test
    fun soundCardShowsSensitivityAndRealtimeLevel() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        bridge.snapshotValue = ControlSnapshot(
            phase = "connected",
            error = null,
            battery = 80u,
            running = true,
            intensity = null,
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
            soundOn = true,
            soundError = null,
            soundLevel = 30,
            soundDb = -12.0,
            soundRunning = true,
        )
        controller.refresh()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithTag("sensitivity-slider").performScrollTo().assertIsDisplayed()
        composeRule.onNodeWithText("敏感度 50 / 100").performScrollTo().assertIsDisplayed()
        composeRule.onNodeWithText("实时音量 30 / 50").performScrollTo().assertIsDisplayed()
        composeRule.onNodeWithText("关闭声音共鸣").performScrollTo().assertIsDisplayed()
    }
}
