package com.pulsemuse.android

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import com.pulsemuse.android.ui.PulseMuseApp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "w400dp-h800dp")
class SessionCardsUiTest {
    @get:Rule
    val composeRule = createComposeRule()

    private fun openAi(bridge: FakeCoreBridge): AppState {
        val state = AppState(bridge, testDeviceController(coreBridge = bridge))
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }
        composeRule.onNodeWithTag("tab-ai").performClick()
        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("ai-create-session").fetchSemanticsNodes().isNotEmpty()
        }
        return state
    }

    @Test
    fun newSessionRequiresPersonaAndUserCardAndShowsOpening() {
        val bridge = FakeCoreBridge()
        val state = openAi(bridge)

        composeRule.onNodeWithTag("ai-create-session").performClick()
        composeRule.onNodeWithTag("new-session-confirm").assertIsNotEnabled()

        composeRule.onNodeWithTag("new-session-name").performTextInput("冒险")
        composeRule.onNodeWithTag("new-session-persona-1").performClick()
        composeRule.onNodeWithTag("new-session-confirm").assertIsNotEnabled()
        composeRule.onNodeWithTag("new-session-user-card-1").performClick()
        composeRule.onNodeWithTag("new-session-worldbook-1").performClick()
        composeRule.onNodeWithTag("new-session-confirm").performClick()

        composeRule.waitUntil(5_000) { state.ai.activeSessionId == 1L }
        assertEquals("冒险", state.ai.snapshot.sessions.single().name)
        assertEquals(1L, state.ai.snapshot.sessions.single().worldbookId)
        composeRule.onNodeWithText("开场白").assertIsDisplayed()
        composeRule.onNodeWithTag("ai-session-title").assertIsDisplayed()
        composeRule.onNodeWithText("冒险").assertIsDisplayed()
    }

    @Test
    fun drawerSwitchesRenamesAndDeletesSessions() {
        val bridge = FakeCoreBridge()
        val state = openAi(bridge)

        // 创建两个会话。
        composeRule.onNodeWithTag("ai-create-session").performClick()
        composeRule.onNodeWithTag("new-session-name").performTextInput("会话一")
        composeRule.onNodeWithTag("new-session-persona-1").performClick()
        composeRule.onNodeWithTag("new-session-user-card-1").performClick()
        composeRule.onNodeWithTag("new-session-confirm").performClick()
        composeRule.waitUntil(5_000) { state.ai.activeSessionId == 1L }

        composeRule.onNodeWithTag("ai-new-session").performClick()
        composeRule.onNodeWithTag("new-session-name").performTextInput("会话二")
        composeRule.onNodeWithTag("new-session-persona-1").performClick()
        composeRule.onNodeWithTag("new-session-user-card-1").performClick()
        composeRule.onNodeWithTag("new-session-confirm").performClick()
        composeRule.waitUntil(5_000) { state.ai.activeSessionId == 2L }

        // 抽屉切换到会话一。
        composeRule.onNodeWithTag("ai-open-drawer").performClick()
        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("drawer-session-1").fetchSemanticsNodes().isNotEmpty()
        }
        composeRule.onNodeWithTag("drawer-session-1").performClick()
        composeRule.waitUntil(5_000) { state.ai.activeSessionId == 1L }

        // 重命名会话一。
        composeRule.onNodeWithTag("ai-open-drawer").performClick()
        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("drawer-rename-1").fetchSemanticsNodes().isNotEmpty()
        }
        composeRule.onNodeWithTag("drawer-rename-1").performClick()
        composeRule.onNodeWithTag("rename-session-input").performTextClearance()
        composeRule.onNodeWithTag("rename-session-input").performTextInput("改名会话")
        composeRule.onNodeWithTag("rename-session-confirm").performClick()
        composeRule.waitUntil(5_000) {
            state.ai.snapshot.sessions.first { it.id == 1L }.name == "改名会话"
        }

        // 删除会话二。
        composeRule.onNodeWithTag("drawer-delete-2").performClick()
        composeRule.onNodeWithTag("delete-session-confirm").performClick()
        composeRule.waitUntil(5_000) { state.ai.snapshot.sessions.size == 1 }
        assertEquals(1L, state.ai.snapshot.sessions.single().id)
        assertEquals("改名会话", state.ai.snapshot.sessions.single().name)
    }

    @Test
    fun roleLibraryManagesPersonasUserCardsAndWorldbooks() {
        val bridge = FakeCoreBridge()
        val state = openAi(bridge)

        composeRule.onNodeWithTag("ai-open-drawer").performClick()
        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("ai-open-library").fetchSemanticsNodes().isNotEmpty()
        }
        composeRule.onNodeWithTag("ai-open-library").performClick()
        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("role-library").fetchSemanticsNodes().isNotEmpty()
        }

        // 新增人设卡（含开场白）。
        composeRule.onNodeWithTag("role-add").performClick()
        composeRule.onNodeWithTag("role-editor-name").performTextInput("女仆")
        composeRule.onNodeWithTag("role-editor-content").performTextInput("你是女仆。")
        composeRule.onNodeWithTag("role-editor-opening").performTextInput("欢迎回来。")
        composeRule.onNodeWithTag("role-editor-save").performClick()
        composeRule.waitUntil(5_000) { state.ai.snapshot.personas.any { it.name == "女仆" } }
        val persona = state.ai.snapshot.personas.first { it.name == "女仆" }
        assertEquals("欢迎回来。", persona.opening)

        // 编辑人设卡。
        composeRule.onNodeWithTag("role-edit-persona-${persona.id}").performScrollTo().performClick()
        composeRule.onNodeWithTag("role-editor-name").performTextClearance()
        composeRule.onNodeWithTag("role-editor-name").performTextInput("女仆改")
        composeRule.onNodeWithTag("role-editor-save").performClick()
        composeRule.waitUntil(5_000) {
            state.ai.snapshot.personas.any { it.id == persona.id && it.name == "女仆改" }
        }

        // 新增主角卡。
        composeRule.onNodeWithTag("role-tab-user-card").performClick()
        composeRule.onNodeWithTag("role-add").performClick()
        composeRule.onNodeWithTag("role-editor-name").performTextInput("主角")
        composeRule.onNodeWithTag("role-editor-content").performTextInput("普通学生。")
        composeRule.onNodeWithTag("role-editor-save").performClick()
        composeRule.waitUntil(5_000) { state.ai.snapshot.userCards.any { it.name == "主角" } }

        // 新增并删除世界书。
        composeRule.onNodeWithTag("role-tab-worldbook").performClick()
        composeRule.onNodeWithTag("role-add").performClick()
        composeRule.onNodeWithTag("role-editor-name").performTextInput("学园")
        composeRule.onNodeWithTag("role-editor-content").performTextInput("海边学园。")
        composeRule.onNodeWithTag("role-editor-save").performClick()
        composeRule.waitUntil(5_000) { state.ai.snapshot.worldbooks.any { it.name == "学园" } }
        val worldbook = state.ai.snapshot.worldbooks.first { it.name == "学园" }
        composeRule.onNodeWithTag("role-delete-worldbook-${worldbook.id}").performScrollTo().performClick()
        composeRule.onNodeWithTag("role-delete-confirm").performClick()
        composeRule.waitUntil(5_000) {
            state.ai.snapshot.worldbooks.none { it.id == worldbook.id }
        }
        assertNull(state.ai.libraryError)
        assertTrue(state.ai.snapshot.personas.any { it.name == "女仆改" })
    }
}
