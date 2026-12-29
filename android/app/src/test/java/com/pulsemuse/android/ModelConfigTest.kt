package com.pulsemuse.android

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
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
@Config(sdk = [34], qualifiers = "w411dp-h891dp")
class ModelConfigTest {
    @get:Rule
    val composeRule = createComposeRule()

    @Test
    fun addProviderFetchSelectModelsAssignRolesAndDelete() {
        val bridge = FakeCoreBridge()
        val state = AppState(bridge, testDeviceController(coreBridge = bridge))
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        composeRule.onNodeWithTag("tab-settings").performClick()
        composeRule.onNodeWithTag("screen-settings")
            .performScrollToNode(hasTestTag("settings-group-模型与角色"))
        composeRule.onNodeWithTag("settings-group-toggle-模型与角色").performClick()
        composeRule.onNodeWithTag("provider-add").performClick()

        composeRule.onNodeWithTag("provider-name").performScrollTo().performTextInput("测试供应商")
        composeRule.onNodeWithTag("provider-base-url").performScrollTo().performTextInput("http://127.0.0.1:9/v1")
        composeRule.onNodeWithTag("provider-api-key").performScrollTo().performTextInput("sk-test")
        composeRule.onNodeWithTag("provider-fetch-models").performScrollTo().performClick()

        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("provider-model-model-a").fetchSemanticsNodes().isNotEmpty()
        }
        composeRule.onNodeWithTag("provider-model-model-a").performScrollTo().performClick()
        composeRule.onNodeWithTag("provider-model-model-a").assertIsOn()
        composeRule.onNodeWithTag("provider-save").performScrollTo().performClick()

        composeRule.waitUntil(5_000) {
            composeRule.onAllNodesWithTag("provider-1").fetchSemanticsNodes().isNotEmpty()
        }
        val saved = bridge.ai.savedProviders.single()
        assertEquals("sk-test", saved.apiKey)
        assertEquals(listOf("model-a"), saved.models)
        composeRule.onNodeWithTag("provider-1").assertExists()
        composeRule.onNodeWithTag("model-1").assertExists()

        composeRule.onNodeWithTag("role-model-chat").performScrollTo().performClick()
        composeRule.onNodeWithTag("role-model-option-chat-1").performClick()
        composeRule.onNodeWithTag("role-effort-chat-medium").performScrollTo().performClick()

        assertEquals(1L, state.ai.snapshot.roles.chat.modelId)
        assertEquals("medium", state.ai.snapshot.roles.chat.reasoningEffort)
        assertTrue(bridge.ai.rolesJsonCalls.last().contains("\"reasoning_effort\":\"medium\""))

        composeRule.onNodeWithTag("provider-delete-1").performScrollTo().performClick()
        composeRule.onNodeWithTag("provider-1").assertDoesNotExist()
        assertEquals(listOf(1L), bridge.ai.deletedProviders)
    }

    @Test
    fun providerSaveFailureKeepsDialogAndShowsError() {
        val bridge = FakeCoreBridge()
        bridge.ai.failSaveProvider = true
        val state = AppState(bridge, testDeviceController(coreBridge = bridge))
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        composeRule.onNodeWithTag("tab-settings").performClick()
        composeRule.onNodeWithTag("screen-settings")
            .performScrollToNode(hasTestTag("settings-group-模型与角色"))
        composeRule.onNodeWithTag("settings-group-toggle-模型与角色").performClick()
        composeRule.onNodeWithTag("provider-add").performClick()
        composeRule.onNodeWithTag("provider-name").performScrollTo().performTextInput("失败供应商")
        composeRule.onNodeWithTag("provider-base-url").performScrollTo().performTextInput("http://127.0.0.1:9/v1")
        composeRule.onNodeWithTag("provider-save").performScrollTo().performClick()

        composeRule.onNodeWithTag("provider-save").performScrollTo().assertIsDisplayed()
        composeRule.onNodeWithTag("model-config-error").performScrollTo().assertIsDisplayed()
    }
}
