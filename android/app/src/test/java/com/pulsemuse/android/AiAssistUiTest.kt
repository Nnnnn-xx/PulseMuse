package com.pulsemuse.android

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import com.pulsemuse.android.ui.PulseMuseApp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "w400dp-h800dp")
class AiAssistUiTest {
    @get:Rule
    val composeRule = createComposeRule()

    private fun openLibrary(bridge: FakeCoreBridge): AppState {
        val state = AppState(bridge, testDeviceController(coreBridge = bridge))
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }
        composeRule.onNodeWithTag("tab-ai").performClick()
        composeRule.onNodeWithTag("ai-open-drawer").performClick()
        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("ai-open-library").fetchSemanticsNodes().isNotEmpty()
        }
        composeRule.onNodeWithTag("ai-open-library").performClick()
        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("role-library").fetchSemanticsNodes().isNotEmpty()
        }
        return state
    }

    @Test
    fun generatesPreviewsEditsAndSavesPersonaCard() {
        val bridge = FakeCoreBridge()
        bridge.ai.assistReplyName = "星野"
        bridge.ai.assistReplyContent = "你是星野。"
        val state = openLibrary(bridge)

        composeRule.onNodeWithTag("role-assist-open").performScrollTo().performClick()
        composeRule.onNodeWithTag("assist-panel").assertIsDisplayed()
        composeRule.onNodeWithTag("assist-generate").assertIsNotEnabled()
        composeRule.onNodeWithTag("assist-mode-polish").performScrollTo().performClick()
        composeRule.onNodeWithTag("assist-mode-generate").performScrollTo().performClick()
        composeRule.onNodeWithTag("assist-request").performScrollTo().performTextInput("写一个温柔的女仆")
        composeRule.onNodeWithTag("assist-generate").performScrollTo().performClick()
        composeRule.waitUntil(5_000) { state.ai.assistResult != null }

        composeRule.onNodeWithTag("assist-result-name").performScrollTo().performTextClearance()
        composeRule.onNodeWithTag("assist-result-name").performTextInput("星野改")
        composeRule.onNodeWithTag("assist-result-content").performScrollTo().performTextClearance()
        composeRule.onNodeWithTag("assist-result-content").performTextInput("你是星野改。")
        composeRule.onNodeWithTag("assist-result-opening").performScrollTo().performTextInput("欢迎回来。")
        composeRule.onNodeWithTag("assist-save").performScrollTo().performClick()

        composeRule.waitUntil(5_000) {
            state.ai.snapshot.personas.any { it.name == "星野改" }
        }
        val call = bridge.ai.assistCalls.single()
        assertEquals("persona", call.kind)
        assertEquals("写一个温柔的女仆", call.request)
        assertTrue(
            state.ai.snapshot.personas.any {
                it.name == "星野改" && it.content == "你是星野改。" && it.opening == "欢迎回来。"
            },
        )
    }

    @Test
    fun polishesSelectedWorldbookAndSavesResult() {
        val bridge = FakeCoreBridge()
        bridge.ai.assistReplyName = "新世界"
        bridge.ai.assistReplyContent = "润色后的世界。"
        val state = openLibrary(bridge)

        composeRule.onNodeWithTag("role-assist-open").performScrollTo().performClick()
        composeRule.onNodeWithTag("assist-kind-worldbook").performScrollTo().performClick()
        composeRule.onNodeWithTag("assist-mode-polish").performScrollTo().performClick()
        composeRule.onNodeWithTag("assist-pick-worldbook-1").performScrollTo().performClick()
        composeRule.onNodeWithTag("assist-generate").performScrollTo().performClick()
        composeRule.waitUntil(5_000) { state.ai.assistResult != null }
        composeRule.onNodeWithTag("assist-save").performScrollTo().performClick()

        composeRule.waitUntil(5_000) {
            state.ai.snapshot.worldbooks.any { it.name == "新世界" }
        }
        val call = bridge.ai.assistCalls.single()
        assertEquals("worldbook", call.kind)
        assertEquals("幻想世界", call.name)
        assertEquals("魔法与冒险。", call.content)
        assertTrue(
            state.ai.snapshot.worldbooks.any {
                it.name == "新世界" && it.content == "润色后的世界。"
            },
        )
    }

    @Test
    fun saveFailureShowsErrorInAssistPanel() {
        val bridge = FakeCoreBridge()
        bridge.ai.assistReplyName = "星野"
        bridge.ai.assistReplyContent = "你是星野。"
        val state = openLibrary(bridge)

        composeRule.onNodeWithTag("role-assist-open").performScrollTo().performClick()
        composeRule.onNodeWithTag("assist-request").performScrollTo().performTextInput("写一个温柔的女仆")
        composeRule.onNodeWithTag("assist-generate").performScrollTo().performClick()
        composeRule.waitUntil(5_000) { state.ai.assistResult != null }

        composeRule.onNodeWithTag("assist-result-name").performScrollTo().performTextClearance()
        composeRule.onNodeWithTag("assist-save").performScrollTo().performClick()
        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("assist-save-error").fetchSemanticsNodes().isNotEmpty()
        }
        composeRule.onNodeWithTag("assist-save-error").assertIsDisplayed()
        assertTrue(state.ai.snapshot.personas.none { it.name == "星野" })
    }
}
