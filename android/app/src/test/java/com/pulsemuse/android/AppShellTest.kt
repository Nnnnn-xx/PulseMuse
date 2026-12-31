package com.pulsemuse.android

import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import com.pulsemuse.android.ui.PulseMuseApp
import com.pulsemuse.core.AppTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class AppShellTest {
    @get:Rule
    val composeRule = createComposeRule()

    @Test
    fun bottomNavigationShowsControlAiServiceSettings() {
        composeRule.setContent {
            PulseMuseApp(
                AppState(FakeCoreBridge(), testDeviceController()),
                FakeBluetoothPermissionUi(),
                FakeSoundPermissionUi(),
            )
        }

        composeRule.onNodeWithTag("tab-control").assertIsDisplayed()
        composeRule.onNodeWithTag("tab-ai").assertIsDisplayed()
        composeRule.onNodeWithTag("tab-service").assertIsDisplayed()
        composeRule.onNodeWithTag("tab-settings").assertIsDisplayed()
        composeRule.onNodeWithTag("tab-service").performClick()
        composeRule.onAllNodesWithText("接口服务").assertCountEquals(1)
    }

    @Test
    fun settingsPageShowsBasicGroupsAndPersistsTheme() {
        val bridge = FakeCoreBridge()
        val state = AppState(bridge, testDeviceController(coreBridge = bridge))
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        composeRule.onNodeWithTag("tab-settings").performClick()
        composeRule.onNodeWithTag("settings-group-toggle-通用").performClick()
        composeRule.onNodeWithTag("theme-深色").performClick()
        assertEquals(AppTheme.DARK, bridge.savedTheme)
        assertEquals(AppTheme.DARK, state.theme)
        assertEquals("""{"appearance":{"theme":"dark"}}""", bridge.configJson)

        listOf("通用", "模型与角色", "对话与记忆", "同步", "关于").forEach { group ->
            composeRule.onNodeWithTag("screen-settings")
                .performScrollToNode(hasTestTag("settings-group-$group"))
            composeRule.onNodeWithTag("settings-group-$group").assertIsDisplayed()
        }

        val restored = AppState(bridge, testDeviceController(coreBridge = bridge))
        assertEquals(AppTheme.DARK, restored.theme)
    }

    @Test
    fun themeSaveFailureKeepsPreviousThemeAndShowsError() {
        val bridge = FakeCoreBridge(AppTheme.LIGHT)
        val state = AppState(bridge, testDeviceController(coreBridge = bridge))
        bridge.failSave = true

        state.selectTheme(AppTheme.DARK)

        assertEquals(AppTheme.LIGHT, state.theme)
        assertNotNull(state.themeError)
    }

    @Test
    fun themeSaveSuccessClearsPreviousError() {
        val bridge = FakeCoreBridge(AppTheme.LIGHT)
        val state = AppState(bridge, testDeviceController(coreBridge = bridge))
        bridge.failSave = true
        state.selectTheme(AppTheme.DARK)
        bridge.failSave = false

        state.selectTheme(AppTheme.DARK)

        assertEquals(AppTheme.DARK, state.theme)
        assertNull(state.themeError)
    }
}
