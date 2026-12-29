package com.pulsemuse.android

import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import com.pulsemuse.android.ui.PulseMuseApp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class MemoryTest {
    @get:Rule
    val composeRule = createComposeRule()

    @Test
    fun memoryScheduleAndContextBudgetPersist() {
        val bridge = FakeCoreBridge()
        val state = AppState(bridge, testDeviceController(coreBridge = bridge))
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        composeRule.onNodeWithTag("tab-settings").performClick()
        composeRule.onNodeWithTag("screen-settings")
            .performScrollToNode(hasTestTag("settings-group-对话与记忆"))
        composeRule.onNodeWithTag("settings-group-toggle-对话与记忆").performClick()
        composeRule.onNodeWithTag("screen-settings")
            .performScrollToNode(hasTestTag("memory-interval-input"))
        composeRule.onNodeWithTag("memory-interval-input").performTextReplacement("4")
        composeRule.onNodeWithTag("memory-ref-input").performTextReplacement("5")
        composeRule.onNodeWithTag("context-budget-input").performTextReplacement("123456")
        composeRule.onNodeWithTag("screen-settings")
            .performScrollToNode(hasTestTag("save-memory-settings"))
        composeRule.onNodeWithTag("save-memory-settings").performClick()

        assertEquals(4, state.ai.snapshot.autoIntervalLayers)
        assertEquals(5, state.ai.snapshot.autoRefLayers)
        assertEquals(123456L, state.ai.snapshot.contextBudget)
        assertTrue(bridge.ai.stateText.contains("\"auto_interval_layers\":4"))
        assertTrue(bridge.ai.stateText.contains("\"auto_ref_layers\":5"))
        assertTrue(bridge.ai.stateText.contains("\"context_budget\":123456"))

        val restored = AppState(bridge, testDeviceController(coreBridge = bridge))
        assertEquals(4, restored.ai.snapshot.autoIntervalLayers)
        assertEquals(5, restored.ai.snapshot.autoRefLayers)
        assertEquals(123456L, restored.ai.snapshot.contextBudget)
    }

    @Test
    fun invalidMemorySettingsShowErrorAndKeepPreviousValues() {
        val bridge = FakeCoreBridge()
        val state = AppState(bridge, testDeviceController(coreBridge = bridge))
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        composeRule.onNodeWithTag("tab-settings").performClick()
        composeRule.onNodeWithTag("screen-settings")
            .performScrollToNode(hasTestTag("settings-group-对话与记忆"))
        composeRule.onNodeWithTag("settings-group-toggle-对话与记忆").performClick()
        composeRule.onNodeWithTag("screen-settings")
            .performScrollToNode(hasTestTag("memory-interval-input"))
        composeRule.onNodeWithTag("memory-interval-input").performTextReplacement("0")
        composeRule.onNodeWithTag("screen-settings")
            .performScrollToNode(hasTestTag("save-memory-settings"))
        composeRule.onNodeWithTag("save-memory-settings").performClick()

        assertNotNull(state.ai.configError)
        assertEquals(2, state.ai.snapshot.autoIntervalLayers)
        assertEquals(3, state.ai.snapshot.autoRefLayers)
    }

    @Test
    fun memoryTablesShowChineseNamesFieldsInOrderAndEditsPersist() {
        val bridge = FakeCoreBridge()
        val state = AppState(bridge, testDeviceController(coreBridge = bridge))
        state.ai.createDefaultSession()
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        composeRule.onNodeWithTag("tab-ai").performClick()
        composeRule.onNodeWithTag("ai-open-memory").performClick()
        composeRule.onNodeWithTag("screen-memory").assertIsDisplayed()
        composeRule.waitUntil(5_000) { state.ai.memoryTables.isNotEmpty() }

        assertEquals(10, state.ai.memoryTables.size)
        assertEquals("全局数据表", state.ai.memoryTables.first().name)
        assertTrue(state.ai.memoryTables.none { it.name.contains("_") })
        assertEquals(
            listOf("当前详细地点", "上轮场景时间", "经过的时间", "当前时间"),
            state.ai.memoryTableDetail!!.columns.map { it.name },
        )
        composeRule.onNodeWithTag("memory-table-name").assertIsDisplayed()
        composeRule.onAllNodesWithText("global_data").assertCountEquals(0)

        state.ai.selectMemoryTable("chronicle")
        assertEquals("纪要表", state.ai.memoryTableDetail!!.name)
        assertEquals(
            listOf("编码索引", "时间跨度", "概览", "纪要", "重要对话"),
            state.ai.memoryTableDetail!!.columns.map { it.name },
        )
        state.ai.selectMemoryTable("global_data")

        composeRule.onNodeWithTag("screen-memory")
            .performScrollToNode(hasTestTag("memory-add-row"))
        composeRule.onNodeWithTag("memory-add-row").performClick()
        composeRule.onNodeWithTag("screen-memory")
            .performScrollToNode(hasTestTag("memory-draft-field-当前详细地点"))
        composeRule.onNodeWithTag("memory-draft-field-当前详细地点").performTextInput("陶艺店")
        composeRule.onNodeWithTag("screen-memory")
            .performScrollToNode(hasTestTag("memory-draft-field-经过的时间"))
        composeRule.onNodeWithTag("memory-draft-field-经过的时间").performTextInput("3小时20分")
        composeRule.onNodeWithTag("screen-memory")
            .performScrollToNode(hasTestTag("memory-draft-field-当前时间"))
        composeRule.onNodeWithTag("memory-draft-field-当前时间").performTextInput("2026-02-03 12:20 周二")
        composeRule.onNodeWithTag("screen-memory")
            .performScrollToNode(hasTestTag("memory-draft-save"))
        composeRule.onNodeWithTag("memory-draft-save").performClick()
        composeRule.waitUntil(5_000) { state.ai.memoryRows.size == 1 }
        assertEquals("陶艺店", state.ai.memoryRows[0].fields["当前详细地点"])

        composeRule.onNodeWithTag("screen-memory")
            .performScrollToNode(hasTestTag("memory-field-1-当前详细地点"))
        composeRule.onNodeWithTag("memory-field-1-当前详细地点").performTextReplacement("图书馆")
        composeRule.onNodeWithTag("screen-memory")
            .performScrollToNode(hasTestTag("memory-save-1"))
        composeRule.onNodeWithTag("memory-save-1").performClick()
        composeRule.waitUntil(5_000) {
            state.ai.memoryRows.firstOrNull()?.fields?.get("当前详细地点") == "图书馆"
        }

        val restored = AppState(bridge, testDeviceController(coreBridge = bridge))
        restored.ai.selectSession(1)
        restored.ai.loadMemoryTables()
        assertEquals("图书馆", restored.ai.memoryRows[0].fields["当前详细地点"])

        composeRule.onNodeWithTag("screen-memory")
            .performScrollToNode(hasTestTag("memory-delete-1"))
        composeRule.onNodeWithTag("memory-delete-1").performClick()
        composeRule.waitUntil(5_000) { state.ai.memoryRows.isEmpty() }
    }

    @Test
    fun manualMemoryUpdateRefreshesTables() {
        val bridge = FakeCoreBridge()
        val state = AppState(bridge, testDeviceController(coreBridge = bridge))
        state.ai.createDefaultSession()
        bridge.ai.onMemoryUpdate = { sessionId ->
            bridge.ai.memoryInsertRows(
                sessionId,
                "chronicle",
                """[{"编码索引":"AM0001","时间跨度":"2026-02-04 08:00 ~ 2026-02-04 08:30","概览":"教室相遇","纪要":"两人第一次交谈。","重要对话":"你好。"}]""",
            )
        }
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        composeRule.onNodeWithTag("tab-ai").performClick()
        composeRule.onNodeWithTag("ai-open-memory").performClick()
        composeRule.onNodeWithTag("screen-memory").assertIsDisplayed()
        composeRule.waitUntil(5_000) { state.ai.memoryTables.isNotEmpty() }
        state.ai.selectMemoryTable("chronicle")
        composeRule.onNodeWithTag("screen-memory")
            .performScrollToNode(hasTestTag("memory-update-now"))
        composeRule.onNodeWithTag("memory-update-now").performClick()
        composeRule.waitUntil(5_000) { state.ai.memoryRows.isNotEmpty() }

        assertEquals(1, bridge.ai.memoryUpdateCalls.size)
        assertEquals("AM0001", state.ai.memoryRows[0].fields["编码索引"])
        assertEquals("记忆整理完成", state.ai.memoryStatus)
    }
}
