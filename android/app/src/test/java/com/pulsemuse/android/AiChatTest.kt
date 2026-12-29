package com.pulsemuse.android

import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import com.pulsemuse.android.ui.PulseMuseApp
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.util.concurrent.CountDownLatch

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "w400dp-h800dp")
class AiChatTest {
    @get:Rule
    val composeRule = createComposeRule()

    @Test
    fun createsSessionAndStreamsChatWithMarkdownBubbles() {
        val bridge = FakeCoreBridge()
        bridge.ai.assistantReply = "**你好**（微笑）"
        val state = AppState(bridge, testDeviceController(coreBridge = bridge))
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        composeRule.onNodeWithTag("tab-ai").performClick()
        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("ai-create-session").fetchSemanticsNodes().isNotEmpty()
        }
        composeRule.onNodeWithTag("ai-create-session").performClick()
        composeRule.onNodeWithTag("new-session-persona-1").performClick()
        composeRule.onNodeWithTag("new-session-user-card-1").performClick()
        composeRule.onNodeWithTag("new-session-confirm").performClick()

        composeRule.waitUntil(5_000) { state.ai.messages.isNotEmpty() }
        composeRule.onNodeWithText("开场白").assertIsDisplayed()

        composeRule.onNodeWithTag("ai-input").performTextInput("你好")
        composeRule.onNodeWithTag("ai-send").performClick()

        composeRule.waitUntil(5_000) { state.ai.messages.size >= 3 && !state.ai.isStreaming }
        composeRule.onNodeWithTag("bubble-user").assertIsDisplayed()
        composeRule.onAllNodesWithTag("bubble-assistant").assertCountEquals(2)
        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithText("你好（微笑）", substring = true)
                .fetchSemanticsNodes().isNotEmpty()
        }
        composeRule.onAllNodesWithText("**", substring = true).assertCountEquals(0)
        composeRule.onAllNodesWithTag("bubble-control-marker").assertCountEquals(0)
    }

    @Test
    fun assistantBubbleThatTriggeredControlShowsMarker() {
        val bridge = FakeCoreBridge()
        bridge.ai.assistantReply = "剧情回复"
        bridge.ai.assistantHasControl = true
        val state = AppState(bridge, testDeviceController(coreBridge = bridge))
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        composeRule.onNodeWithTag("tab-ai").performClick()
        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("ai-create-session").fetchSemanticsNodes().isNotEmpty()
        }
        composeRule.onNodeWithTag("ai-create-session").performClick()
        composeRule.onNodeWithTag("new-session-persona-1").performClick()
        composeRule.onNodeWithTag("new-session-user-card-1").performClick()
        composeRule.onNodeWithTag("new-session-confirm").performClick()
        composeRule.waitUntil(5_000) { state.ai.messages.isNotEmpty() }

        composeRule.onNodeWithTag("ai-input").performTextInput("你好")
        composeRule.onNodeWithTag("ai-send").performClick()

        composeRule.waitUntil(5_000) { state.ai.messages.size >= 3 && !state.ai.isStreaming }
        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("bubble-control-marker").fetchSemanticsNodes().isNotEmpty()
        }
        composeRule.onNodeWithTag("bubble-control-marker").performScrollTo().assertIsDisplayed()
    }

    @Test
    fun showsStreamingIndicatorUntilReplyCompletes() {
        val bridge = FakeCoreBridge()
        bridge.ai.assistantReply = "流式回复"
        bridge.ai.onSend = { _, _, _ -> }
        bridge.ai.sendGate = CountDownLatch(1)
        val state = AppState(bridge, testDeviceController(coreBridge = bridge))
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        composeRule.onNodeWithTag("tab-ai").performClick()
        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("ai-create-session").fetchSemanticsNodes().isNotEmpty()
        }
        composeRule.onNodeWithTag("ai-create-session").performClick()
        composeRule.onNodeWithTag("new-session-persona-1").performClick()
        composeRule.onNodeWithTag("new-session-user-card-1").performClick()
        composeRule.onNodeWithTag("new-session-confirm").performClick()
        composeRule.waitUntil(5_000) { state.ai.messages.isNotEmpty() }

        composeRule.onNodeWithTag("ai-input").performTextInput("你好")
        composeRule.onNodeWithTag("ai-send").performClick()

        composeRule.waitUntil(5_000) { state.ai.isStreaming }
        composeRule.onNodeWithTag("ai-message-user").assertIsDisplayed()
        composeRule.onNodeWithText("正在生成…").assertIsDisplayed()
        composeRule.onNodeWithTag("ai-stop").assertIsDisplayed()

        bridge.ai.sendGate!!.countDown()
        composeRule.waitUntil(5_000) { !state.ai.isStreaming && state.ai.messages.size >= 3 }
        composeRule.onNodeWithText("流式回复", substring = true).assertIsDisplayed()
    }

    @Test
    fun chatFailureShowsError() {
        val bridge = FakeCoreBridge()
        bridge.ai.failSend = true
        val state = AppState(bridge, testDeviceController(coreBridge = bridge))
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        composeRule.onNodeWithTag("tab-ai").performClick()
        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("ai-create-session").fetchSemanticsNodes().isNotEmpty()
        }
        composeRule.onNodeWithTag("ai-create-session").performClick()
        composeRule.onNodeWithTag("new-session-persona-1").performClick()
        composeRule.onNodeWithTag("new-session-user-card-1").performClick()
        composeRule.onNodeWithTag("new-session-confirm").performClick()
        composeRule.waitUntil(5_000) { state.ai.messages.isNotEmpty() }

        composeRule.onNodeWithTag("ai-input").performTextInput("你好")
        composeRule.onNodeWithTag("ai-send").performClick()

        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("ai-chat-error").fetchSemanticsNodes().isNotEmpty()
        }
        composeRule.onNodeWithTag("ai-chat-error").assertIsDisplayed()
    }
}
