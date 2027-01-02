package com.pulsemuse.android

import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import com.pulsemuse.android.ui.PulseMuseApp
import com.pulsemuse.android.ui.currentWaveLevels
import com.pulsemuse.android.ui.deriveDeviceHudView
import com.pulsemuse.android.ui.memoryFieldEntries
import com.pulsemuse.android.ui.orderedHudTables
import com.pulsemuse.core.ControlSnapshot
import com.pulsemuse.core.WaveSnapshot
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class DeviceStatusBarTest {
    @get:Rule
    val composeRule = createComposeRule()

    private fun snapshot(
        connected: Boolean = true,
        running: Boolean? = true,
        intensity: Int = 60,
        waveActive: Boolean = true,
        strength: Double = 60.0,
        remaining: Double = 12.5,
        elapsed: Double = 17.5,
        duration: Double = 30.0,
        looping: Boolean = false,
    ) = ControlSnapshot(
        phase = if (connected) "connected" else "disconnected",
        error = null,
        battery = 80u,
        running = running,
        intensity = null,
        connected = connected,
        selectedAddress = "AA:BB",
        selectedName = "TF-ROCK",
        mode = 1u,
        heating = false,
        wave = WaveSnapshot(
            active = waveActive,
            looping = looping,
            index = 1u,
            total = 2u,
            strength = strength,
            remaining = remaining,
            elapsed = elapsed,
            duration = duration,
        ),
        soundOn = false,
        soundError = null,
        soundLevel = 0,
        soundDb = -120.0,
        soundRunning = false,
        aiControlled = false,
        interfaceControlled = false,
    )

    private fun setupState(
        bridge: FakeCoreBridge,
        deviceBridge: FakeDeviceControlBridge,
    ): AppState {
        val state = AppState(
            bridge,
            testDeviceController(bridge = deviceBridge, coreBridge = bridge),
        )
        state.ai.createDefaultSession()
        bridge.ai.memoryInsertRows(
            1L,
            "global_data",
            """[{"当前详细地点":"陶艺店","上轮场景时间":"2026-02-03 11:50 周二","经过的时间":"30分","当前时间":"2026-02-03 12:20 周二"}]""",
        )
        return state
    }

    private fun openAiTab() {
        composeRule.onNodeWithTag("tab-ai").performClick()
        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("device-status-mini").fetchSemanticsNodes().isNotEmpty()
        }
    }

    @Test
    fun miniStatusBarShowsWaveformIntensityCountdownAndGlobalData() {
        val bridge = FakeCoreBridge()
        val deviceBridge = FakeDeviceControlBridge(snapshotValue = snapshot())
        val state = setupState(bridge, deviceBridge)
        composeRule.setContent {
            PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi())
        }
        openAiTab()

        composeRule.onNodeWithTag("device-status-mini").assertIsDisplayed()
        composeRule.onNodeWithTag("device-status-waveform", useUnmergedTree = true)
            .assertIsDisplayed()
        composeRule.onNodeWithTag("device-status-intensity", useUnmergedTree = true)
            .assertTextContains("60", substring = true)
        composeRule.onNodeWithTag("device-status-countdown", useUnmergedTree = true)
            .assertTextContains("17/30 秒", substring = true)
        composeRule.onNodeWithTag("device-status-location", useUnmergedTree = true)
            .assertTextContains("陶艺店", substring = true)
        composeRule.onNodeWithTag("device-status-time", useUnmergedTree = true)
            .assertTextContains("2026-02-03 12:20 周二", substring = true)
    }

    @Test
    fun tappingMiniBarExpandsFullStatusBarWithVibrationAndMemorySections() {
        val bridge = FakeCoreBridge()
        val deviceBridge = FakeDeviceControlBridge(snapshotValue = snapshot())
        val state = setupState(bridge, deviceBridge)
        composeRule.setContent {
            PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi())
        }
        openAiTab()

        composeRule.onAllNodesWithTag("device-status-full").assertCountEquals(0)
        composeRule.onNodeWithTag("device-status-mini").performClick()

        composeRule.onNodeWithTag("device-status-full").assertIsDisplayed()
        composeRule.onNodeWithTag("device-status-section-vibration").assertIsDisplayed()
        composeRule.onNodeWithTag("device-status-stop").assertIsEnabled()
        composeRule.onNodeWithTag("device-status-mini").assertIsDisplayed()
        composeRule.onNodeWithTag("ai-input").assertIsDisplayed()

        composeRule.waitUntil(5_000) { state.ai.deviceHudTables.isNotEmpty() }
        composeRule.onNodeWithTag("device-status-full")
            .performScrollToNode(hasTestTag("device-status-section-memory"))
        composeRule.onNodeWithTag("device-status-section-memory").assertIsDisplayed()
        composeRule.onNodeWithTag("device-status-full")
            .performScrollToNode(hasTestTag("device-status-table-global_data"))
        composeRule.onNodeWithTag("device-status-table-global_data").assertIsDisplayed()
        composeRule.onNodeWithTag("device-status-table-toggle-global_data").performClick()
        composeRule.onAllNodesWithText("global_data").assertCountEquals(0)
        composeRule.onAllNodesWithText("全局数据表").assertCountEquals(1)

        composeRule.onNodeWithTag("device-status-full")
            .performScrollToNode(hasTestTag("device-status-field-global_data-1-当前详细地点"))
        composeRule.onNodeWithTag("device-status-field-global_data-1-当前详细地点")
            .assertIsDisplayed()

        composeRule.onNodeWithTag("device-status-mini").performClick()
        composeRule.onAllNodesWithTag("device-status-full").assertCountEquals(0)
        composeRule.onNodeWithTag("device-status-mini").assertIsDisplayed()
    }

    @Test
    fun stopButtonDisabledWhenIdleAndEnabledWhenVibrating() {
        val bridge = FakeCoreBridge()
        val deviceBridge = FakeDeviceControlBridge(
            snapshotValue = snapshot(
                connected = false,
                running = false,
                intensity = 0,
                waveActive = false,
            ),
        )
        val state = setupState(bridge, deviceBridge)
        composeRule.setContent {
            PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi())
        }
        openAiTab()
        composeRule.onNodeWithTag("device-status-mini").performClick()
        composeRule.onNodeWithTag("device-status-stop").assertIsNotEnabled()

        deviceBridge.snapshotValue = snapshot()
        state.device.refresh()
        composeRule.waitForIdle()
        composeRule.onNodeWithTag("device-status-stop").assertIsEnabled()
        composeRule.onNodeWithTag("device-status-stop").performClick()
        assertEquals(1, deviceBridge.stopCalls)
    }

    @Test
    fun miniBarSitsDirectlyAboveInput() {
        val bridge = FakeCoreBridge()
        val deviceBridge = FakeDeviceControlBridge(snapshotValue = snapshot())
        val state = setupState(bridge, deviceBridge)
        composeRule.setContent {
            PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi())
        }
        openAiTab()

        val mini = composeRule.onNodeWithTag("device-status-mini").getUnclippedBoundsInRoot()
        val input = composeRule.onNodeWithTag("ai-input").getUnclippedBoundsInRoot()
        assertTrue(mini.bottom.value <= input.top.value + 1f)
    }

    @Test
    fun hudViewDerivesCountdownAndActiveState() {
        val active = deriveDeviceHudView(
            ControlUiState(
                connected = true,
                running = true,
                intensity = 40,
                wave = WaveProgress(
                    active = true,
                    index = 1,
                    total = 2,
                    strength = 60.0,
                    remaining = 12.5,
                    elapsed = 17.5,
                    duration = 30.0,
                ),
            ),
        )
        assertTrue(active.active)
        assertEquals(60, active.strength)
        assertEquals("17/30 秒", active.countdown)

        val idle = deriveDeviceHudView(ControlUiState())
        assertFalse(idle.active)
        assertEquals("--", idle.countdown)

        val running = deriveDeviceHudView(
            ControlUiState(connected = true, running = true, intensity = 40),
        )
        assertEquals("恒定", running.mode)
        assertEquals("震动中", running.title)
        assertEquals("序列", active.mode)
        assertEquals("波形播放中", active.title)

        val aiWave = deriveDeviceHudView(
            ControlUiState(
                connected = true,
                running = true,
                aiControlled = true,
                wave = WaveProgress(
                    active = true,
                    index = 1,
                    total = 2,
                    strength = 60.0,
                    remaining = 12.5,
                    elapsed = 17.5,
                    duration = 30.0,
                ),
            ),
        )
        assertEquals("序列", aiWave.mode)
        assertEquals("AI 控制中", aiWave.title)

        val interfaceWave = deriveDeviceHudView(
            ControlUiState(
                connected = true,
                running = true,
                interfaceControlled = true,
                wave = WaveProgress(
                    active = true,
                    index = 1,
                    total = 2,
                    strength = 30.0,
                    remaining = 5.0,
                    elapsed = 1.0,
                    duration = 10.0,
                ),
            ),
        )
        assertEquals("序列", interfaceWave.mode)
        assertEquals("接口控制中", interfaceWave.title)

        val aiRunning = deriveDeviceHudView(
            ControlUiState(connected = true, running = true, intensity = 40, aiControlled = true),
        )
        assertEquals("恒定", aiRunning.mode)
        assertEquals("AI 控制中", aiRunning.title)
        assertEquals("AI 正在控制设备 · 强度 40 / 100", aiRunning.summary)

        val interfaceRunning = deriveDeviceHudView(
            ControlUiState(
                connected = true,
                running = true,
                intensity = 40,
                interfaceControlled = true,
            ),
        )
        assertEquals("恒定", interfaceRunning.mode)
        assertEquals("接口控制中", interfaceRunning.title)
        assertEquals("接口正在控制设备 · 强度 40 / 100", interfaceRunning.summary)

        val interfacePreset = deriveDeviceHudView(
            ControlUiState(
                connected = true,
                running = true,
                intensity = 40,
                mode = 3,
                interfaceControlled = true,
            ),
        )
        assertEquals("模式 3", interfacePreset.mode)
        assertEquals("接口控制中", interfacePreset.title)

        val disconnected = deriveDeviceHudView(ControlUiState(connected = false))
        assertEquals("设备未连接", disconnected.title)
        assertEquals("等待连接设备", disconnected.summary)
        assertEquals(false, disconnected.active)
        assertEquals(0, disconnected.strength)
    }

    @Test
    fun orderedHudTablesPutsGlobalDataFirstAndMemoryFieldsFollowColumnOrder() {
        val columns = listOf(
            MemoryColumn("当前详细地点", "str", true, 100, "", null, emptyList(), null, null),
            MemoryColumn("上轮场景时间", "str", false, 30, "", null, emptyList(), null, null),
            MemoryColumn("经过的时间", "str", true, 40, "", null, emptyList(), null, null),
            MemoryColumn("当前时间", "str", true, 30, "", null, emptyList(), null, null),
        )
        val row = MemoryRow(
            1,
            linkedMapOf(
                "当前时间" to "2026-02-03 12:20 周二",
                "当前详细地点" to "陶艺店",
                "经过的时间" to "30分",
            ),
        )
        assertEquals(
            listOf(
                "当前详细地点" to "陶艺店",
                "经过的时间" to "30分",
                "当前时间" to "2026-02-03 12:20 周二",
            ),
            memoryFieldEntries(columns, row),
        )
        val tables = listOf(
            DeviceHudTable(
                MemoryTableSummary(
                    "protagonist_info", "主角信息表", 0, true, "full", "完整注入", emptyList(),
                ),
                emptyList(),
            ),
            DeviceHudTable(
                MemoryTableSummary(
                    "global_data", "全局数据表", 1, true, "full", "完整注入", columns,
                ),
                listOf(row),
            ),
        )
        assertEquals(
            listOf("global_data", "protagonist_info"),
            orderedHudTables(tables).map { it.summary.id },
        )
    }

    @Test
    fun presetModeUsesIntensityAndWaveUsesRunningSnapshot() {
        // TF-ROCK 预设播放时 intensity=0，不应把残留的 vibrationALevel 当成曲线级别。
        val preset = ControlUiState(
            phase = "connected",
            connected = true,
            running = true,
            intensity = 0,
            vibrationALevel = 50,
            mode = 2,
            caps = DeviceCaps(stretch = false, presets = true, heat = true),
        )
        assertEquals(Triple(0f, 0f, 0f), currentWaveLevels(preset))

        // AfterKiss 序列以运行中快照的通道值为准，不受本地 waveSteps 缺失/过期影响。
        val wave = ControlUiState(
            phase = "connected",
            connected = true,
            running = true,
            caps = DeviceCaps(stretch = true, vibrationChannels = 2, presets = false, heat = false),
            wave = WaveProgress(
                active = true,
                index = 1,
                total = 1,
                strength = 7.0,
                stretch = 5.0,
                vibrationA = 6.0,
                vibrationB = 7.0,
            ),
            waveSteps = listOf(WaveStepSpec(strength = 99.0, seconds = 5.0, stretch = 99.0, vibrationB = 99.0)),
        )
        val levels = currentWaveLevels(wave)
        assertEquals(0.05f, levels.first, 0.0001f)
        assertEquals(0.06f, levels.second, 0.0001f)
        assertEquals(0.07f, levels.third, 0.0001f)
        val hud = deriveDeviceHudView(wave)
        assertTrue(hud.summary.contains("伸缩 5%"))
        assertTrue(hud.summary.contains("震动 6%/7%"))
    }
}
