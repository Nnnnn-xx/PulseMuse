package com.pulsemuse.android

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeRight
import com.pulsemuse.android.ui.ControlScreen
import com.pulsemuse.core.BleCapabilities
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
            aiControlled = false,
            interfaceControlled = false,
        )
        controller.refresh()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithText("状态：已连接").assertIsDisplayed()
        composeRule.onNodeWithTag("control-dashboard").assertIsDisplayed()
        composeRule.onNodeWithText("80%").assertExists()
        composeRule.onNodeWithTag("dashboard-waveform").assertIsDisplayed()
        composeRule.onNodeWithTag("dashboard-stop").assertIsEnabled()
        composeRule.onNodeWithTag("device-AA:BB").assertDoesNotExist()
        composeRule.onNodeWithTag("intensity-slider").performScrollTo().assertIsEnabled()
        composeRule.onNodeWithTag("dashboard-stop").performClick()
        assertEquals(listOf(0), bridge.intensities)

        bridge.snapshotValue = bridge.snapshotValue.copy(running = true)
        controller.refresh()
        composeRule.onNodeWithText("停止").assertExists()
        composeRule.onNodeWithTag("dashboard-stop").performClick()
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
            aiControlled = false,
            interfaceControlled = false,
        )
        controller.refresh()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithTag("preset-7").performScrollTo().performClick()
        assertEquals(listOf(7), bridge.modes)
        composeRule.onNodeWithTag("heat-switch").performScrollTo().performClick()
        assertEquals(listOf(true), bridge.heats)

        composeRule.onNodeWithTag("control-tab-wave").performScrollTo().performClick()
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
            aiControlled = false,
            interfaceControlled = false,
        )
        controller.refresh()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }
        composeRule.onNodeWithTag("intensity-slider").performScrollTo()
            .performTouchInput { swipeRight() }
        composeRule.waitForIdle()
        assertEquals(emptyList<Int>(), bridge.intensities)
        composeRule.onNodeWithTag("dashboard-stop").assertIsEnabled()
        composeRule.onNodeWithTag("dashboard-stop").performClick()
        assertEquals(listOf(0), bridge.intensities)
    }

    @Test
    fun dragCancelledByEnabledChangeClearsRunningState() {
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
            aiControlled = false,
            interfaceControlled = false,
        )
        controller.refresh()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }
        composeRule.onNodeWithTag("control-tab-drag").performScrollTo().performClick()
        composeRule.onNodeWithTag("drag-pad").performScrollTo().performTouchInput {
            down(center)
            moveBy(Offset(0f, -60f))
        }
        composeRule.waitForIdle()
        assert(bridge.intensities.isNotEmpty())

        // 拖动中 enabled 变成 false（外部开始波形），手势协程被取消，应结束拖动并停止输出。
        bridge.snapshotValue = bridge.snapshotValue.copy(
            wave = bridge.snapshotValue.wave.copy(active = true, total = 1u, duration = 5.0, remaining = 5.0),
        )
        controller.refresh()
        composeRule.waitForIdle()
        composeRule.onNodeWithTag("drag-pad").performTouchInput { up() }
        composeRule.waitForIdle()
        assertEquals(1, bridge.stopCalls)
        composeRule.onNodeWithTag("control-tab-intensity").performScrollTo().performClick()
        composeRule.onNodeWithText("当前模式：序列").assertIsDisplayed()
    }

    @Test
    fun disconnectedDeviceDisablesIntensityAndStop() {
        val controller = testDeviceController()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithText("状态：未连接").assertIsDisplayed()
        composeRule.onNodeWithTag("intensity-slider").assertIsNotEnabled()
        composeRule.onNodeWithTag("control-tab-sound").performScrollTo().performClick()
        composeRule.onNodeWithTag("sound-toggle").assertIsNotEnabled()
        composeRule.onNodeWithTag("control-tab-wave").performScrollTo().performClick()
        composeRule.onNodeWithTag("wave-add-step").performScrollTo().assertIsDisplayed()
        composeRule.onNodeWithTag("control-tab-intensity").performScrollTo().performClick()
        composeRule.onNodeWithTag("intensity-slider").performScrollTo().assertIsDisplayed()
    }

    @Test
    fun dashboardShowsLiveWaveInfoAndDisconnects() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        bridge.snapshotValue = ControlSnapshot(
            phase = "connected",
            error = null,
            battery = 80u,
            running = true,
            intensity = 0u,
            connected = true,
            selectedAddress = "AA:BB",
            selectedName = "TF-ROCK",
            mode = null,
            heating = false,
            wave = WaveSnapshot(
                active = true,
                looping = true,
                index = 1u,
                total = 2u,
                strength = 60.0,
                remaining = 12.5,
                elapsed = 17.5,
                duration = 30.0,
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
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithTag("control-dashboard").assertIsDisplayed()
        composeRule.onNodeWithTag("dashboard-strength").assertExists()
        composeRule.onNodeWithText("60 / 100").assertExists()
        composeRule.onNodeWithTag("dashboard-mode").assertExists()
        composeRule.onNodeWithText("17/∞").assertExists()
        composeRule.onNodeWithText("80%").assertExists()
        composeRule.onNodeWithTag("dashboard-stop").assertIsEnabled().performClick()
        assertEquals(1, bridge.stopCalls)

        composeRule.onNodeWithTag("dashboard-disconnect").performClick()
        assertEquals(1, bridge.disconnectCalls)
        bridge.snapshotValue = bridge.snapshotValue.copy(
            phase = "disconnected",
            connected = false,
            running = false,
            wave = bridge.snapshotValue.wave.copy(active = false),
        )
        controller.refresh()
        composeRule.onNodeWithTag("control-dashboard").assertDoesNotExist()
        composeRule.onNodeWithTag("scan-button").assertIsDisplayed()
    }

    @Test
    fun dashboardShowsPresetModeAndStopEnabled() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        bridge.snapshotValue = ControlSnapshot(
            phase = "connected",
            error = null,
            battery = 80u,
            running = true,
            intensity = 0u,
            connected = true,
            selectedAddress = "AA:BB",
            selectedName = "TF-ROCK",
            mode = 3u,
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
            aiControlled = false,
            interfaceControlled = false,
        )
        controller.refresh()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithTag("control-dashboard").assertIsDisplayed()
        composeRule.onNodeWithText("模式 3").assertExists()
        composeRule.onNodeWithTag("dashboard-stop").assertIsEnabled()
    }

    @Test
    fun dashboardShowsWaveProgressAndSoundOutput() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        bridge.snapshotValue = connectedWaveSnapshot(looping = false, strength = 40.0)
        controller.refresh()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithText("5/20 秒").assertExists()
        composeRule.onNodeWithText("40 / 100").assertExists()

        bridge.snapshotValue = connectedWaveSnapshot(active = false).copy(
            soundOn = true,
            soundRunning = true,
            soundLevel = 22,
            soundDb = -14.0,
        )
        controller.refresh()
        composeRule.waitForIdle()
        composeRule.onNodeWithText("44 / 100").assertExists()
        composeRule.onNodeWithTag("dashboard-stop").assertIsEnabled()
    }

    @Test
    fun waveTabShowsActionErrorAndKeepsInputsAcrossTabs() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        bridge.snapshotValue = connectedWaveSnapshot(active = false)
        controller.refresh()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithTag("control-tab-wave").performScrollTo().performClick()
        composeRule.onNodeWithTag("wave-strength-input").performScrollTo()
            .performTextReplacement("200")
        composeRule.onNodeWithTag("wave-seconds-input").performScrollTo()
            .performTextReplacement("9")
        composeRule.onNodeWithTag("wave-add-step").performScrollTo().performClick()
        composeRule.waitForIdle()
        composeRule.onNodeWithTag("action-error").assertExists()
        composeRule.onNodeWithText("强度必须在 0–100 之间").assertExists()

        composeRule.onNodeWithTag("control-tab-intensity").performScrollTo().performClick()
        composeRule.onNodeWithTag("control-tab-wave").performScrollTo().performClick()
        composeRule.onNodeWithTag("wave-strength-input").performScrollTo().assert(
            SemanticsMatcher.expectValue(SemanticsProperties.EditableText, AnnotatedString("200")),
        )
        composeRule.onNodeWithTag("wave-seconds-input").assert(
            SemanticsMatcher.expectValue(SemanticsProperties.EditableText, AnnotatedString("9")),
        )
    }

    private fun connectedWaveSnapshot(
        active: Boolean = true,
        looping: Boolean = false,
        strength: Double = 60.0,
    ) = ControlSnapshot(
        phase = "connected",
        error = null,
        battery = 80u,
        running = true,
        intensity = 0u,
        connected = true,
        selectedAddress = "AA:BB",
        selectedName = "TF-ROCK",
        mode = null,
        heating = false,
        wave = WaveSnapshot(
            active = active,
            looping = looping,
            index = if (active) 1u else 0u,
            total = if (active) 2u else 0u,
            strength = strength,
            remaining = 15.0,
            elapsed = 5.0,
            duration = 20.0,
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
            aiControlled = false,
            interfaceControlled = false,
        )
        controller.refresh()
        val soundPermissions = FakeSoundPermissionUi()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), soundPermissions, polling = false)
        }

        composeRule.onNodeWithTag("control-tab-sound").performScrollTo().performClick()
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
            aiControlled = false,
            interfaceControlled = false,
        )
        controller.refresh()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithTag("control-tab-sound").performScrollTo().performClick()
        composeRule.onNodeWithTag("sensitivity-slider").performScrollTo().assertIsDisplayed()
        composeRule.onNodeWithText("敏感度 50 / 100").performScrollTo().assertIsDisplayed()
        composeRule.onNodeWithText("实时音量 30 / 50").performScrollTo().assertIsDisplayed()
        composeRule.onNodeWithText("关闭声音共鸣").performScrollTo().assertIsDisplayed()
    }

    @Test
    fun afterKissShowsThreeSlidersWithoutPresetsAndThreeWaveInputs() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        bridge.capabilitiesValue = BleCapabilities(
            vibration = true,
            stretch = true,
            vibrationChannels = 2u,
            presets = false,
            heat = false,
            wave = true,
            soundMapping = true,
        )
        bridge.snapshotValue = connectedWaveSnapshot(active = false).copy(
            running = false,
            selectedName = "AfterKiss",
        )
        controller.refresh()
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithTag("multi-channel-card").performScrollTo().assertIsDisplayed()
        composeRule.onNodeWithTag("stretch-slider").assertExists()
        composeRule.onNodeWithTag("vibration-a-slider").assertExists()
        composeRule.onNodeWithTag("vibration-b-slider").assertExists()
        composeRule.onNodeWithTag("intensity-slider").assertDoesNotExist()
        composeRule.onNodeWithTag("preset-1").assertDoesNotExist()
        composeRule.onNodeWithTag("heat-switch").assertDoesNotExist()

        composeRule.onNodeWithTag("dashboard-stop").performScrollTo().performClick()
        assertEquals(listOf(Triple(0, 0, 0)), bridge.levelCalls)

        composeRule.onNodeWithTag("control-tab-wave").performScrollTo().performClick()
        composeRule.onNodeWithTag("wave-stretch-input").performScrollTo().performTextReplacement("10")
        composeRule.onNodeWithTag("wave-strength-input").performScrollTo().performTextReplacement("50")
        composeRule.onNodeWithTag("wave-vibration-b-input").performScrollTo().performTextReplacement("80")
        composeRule.onNodeWithTag("wave-seconds-input").performScrollTo().performTextReplacement("5")
        composeRule.onNodeWithTag("wave-add-step").performScrollTo().performClick()
        assertEquals(
            listOf(WaveStepSpec(50.0, 5.0, 10.0, 80.0)),
            controller.state.waveSteps,
        )
        composeRule.onNodeWithTag("wave-step-0").performScrollTo()
            .assert( androidx.compose.ui.test.hasText("伸缩 10 · 震动 50/80 · 5.0s", substring = true) )
    }

    @Test
    fun deviceKindPreviewSwitchesControlLayoutBeforeConnecting() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }

        // 默认 TF-ROCK：单强度滑块 + 预设模式
        composeRule.onNodeWithTag("intensity-slider").performScrollTo().assertExists()
        composeRule.onNodeWithTag("preset-1").assertExists()

        // 未连接时切到 AfterKiss：立即预览三通道布局并隐藏预设
        composeRule.onNodeWithTag("device-kind-afterkiss").performScrollTo().performClick()
        composeRule.onNodeWithTag("multi-channel-card").performScrollTo().assertIsDisplayed()
        composeRule.onNodeWithTag("stretch-slider").assertExists()
        composeRule.onNodeWithTag("vibration-a-slider").assertExists()
        composeRule.onNodeWithTag("vibration-b-slider").assertExists()
        composeRule.onNodeWithTag("intensity-slider").assertDoesNotExist()
        composeRule.onNodeWithTag("preset-1").assertDoesNotExist()
        assertEquals(listOf("afterkiss"), bridge.deviceKinds)

        composeRule.onNodeWithTag("control-tab-wave").performScrollTo().performClick()
        composeRule.onNodeWithTag("wave-stretch-input").performScrollTo().assertExists()
        composeRule.onNodeWithTag("wave-vibration-b-input").assertExists()
    }

    @Test
    fun deviceKindChipSelectsAfterKissBeforeConnecting() {
        val bridge = FakeDeviceControlBridge()
        val scanner = FakeBleScanner(listOf(BleDevice("CC:DD", "AfterKiss", -35)))
        val controller = testDeviceController(bridge = bridge, scanner = scanner)
        composeRule.setContent {
            ControlScreen(controller, FakeBluetoothPermissionUi(), FakeSoundPermissionUi(), polling = false)
        }

        composeRule.onNodeWithTag("device-kind-afterkiss").performScrollTo().performClick()
        composeRule.onNodeWithTag("scan-button").performScrollTo().performClick()
        composeRule.onNodeWithTag("device-CC:DD").performScrollTo().performClick()
        composeRule.onNodeWithTag("connect-button").performScrollTo().performClick()
        assertEquals(listOf("afterkiss"), bridge.connectKinds)
        assertEquals(listOf<Pair<String?, String>>("CC:DD" to "AfterKiss"), bridge.connectCalls)
    }
}
