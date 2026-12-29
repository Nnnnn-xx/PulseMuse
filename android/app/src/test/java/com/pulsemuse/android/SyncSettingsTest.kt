package com.pulsemuse.android

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import com.pulsemuse.android.core.InMemorySecureStorage
import com.pulsemuse.android.ui.PulseMuseApp
import com.pulsemuse.core.CoreException
import com.pulsemuse.core.SyncItems
import com.pulsemuse.core.SyncResult
import com.pulsemuse.core.SyncSettings
import kotlinx.coroutines.Dispatchers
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
class SyncSettingsTest {
    @get:Rule
    val composeRule = createComposeRule()

    private fun state(
        bridge: FakeCoreBridge,
        storage: InMemorySecureStorage = InMemorySecureStorage(),
    ) = AppState(
        bridge,
        testDeviceController(coreBridge = bridge),
        storage,
        Dispatchers.Unconfined,
        Dispatchers.Unconfined,
    )

    private fun defaultItems() = SyncItems(
        skill = true,
        systemPrompt = true,
        personas = false,
        worldbooks = false,
        userCards = false,
        sessions = false,
        modelConfig = false,
    )

    private fun configuredBridge() = FakeCoreBridge().apply {
        syncSettings = SyncSettings(
            url = "https://dav.example/root",
            username = "alice",
            appPassword = "app-secret",
            items = defaultItems(),
        )
    }

    private fun openSettingsGroup(title: String) {
        composeRule.onNodeWithTag("tab-settings").performClick()
        composeRule.onNodeWithTag("screen-settings")
            .performScrollToNode(hasTestTag("settings-group-$title"))
        composeRule.onNodeWithTag("settings-group-toggle-$title").performClick()
    }

    private fun click(tag: String) {
        composeRule.onNodeWithTag(tag).performScrollTo().performClick()
    }

    private fun type(tag: String, text: String) {
        composeRule.onNodeWithTag(tag).performScrollTo().performTextInput(text)
    }

    private fun replace(tag: String, text: String) {
        composeRule.onNodeWithTag(tag).performScrollTo().performTextReplacement(text)
    }

    @Test
    fun webDavSettingsSaveAndTestConnection() {
        val bridge = FakeCoreBridge()
        val state = state(bridge)
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        openSettingsGroup("同步")
        type("webdav-url", "https://dav.example/root")
        type("webdav-username", "alice")
        type("webdav-app-password", "app-secret")
        click("webdav-save")

        assertEquals("https://dav.example/root", bridge.syncSettings.url)
        assertEquals("alice", bridge.syncSettings.username)
        assertEquals("app-secret", bridge.syncSettings.appPassword)

        click("webdav-test")
        composeRule.onNodeWithTag("webdav-connection-status").performScrollTo().assertIsDisplayed()

        bridge.connectionError = CoreException.Sync("WebDAV 认证失败")
        click("webdav-test")
        composeRule.onNodeWithTag("webdav-connection-error").performScrollTo().assertIsDisplayed()
    }

    @Test
    fun syncPasswordIsStoredInSecureStorageAndNotConfig() {
        val bridge = FakeCoreBridge()
        val storage = InMemorySecureStorage()
        val state = state(bridge, storage)
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        openSettingsGroup("同步")
        type("sync-password", "sync-secret")
        click("sync-password-save")

        assertEquals("sync-secret", storage.readSyncPassword())
        assertEquals("sync-secret", state.syncPassword)
        assertFalse(bridge.configJson.contains("sync-secret"))
    }

    @Test
    fun syncNowCallsBridgeWithPasswordAndShowsResult() {
        val bridge = configuredBridge().apply {
            syncResult = SyncResult(
                pushed = listOf("skill"),
                pulled = emptyList(),
                conflicts = emptyList(),
                deletedLocal = emptyList(),
                deletedRemote = emptyList(),
                message = "同步完成：上传 1 项",
            )
        }
        val state = state(bridge, InMemorySecureStorage("sync-secret"))
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        openSettingsGroup("同步")
        click("sync-now")

        assertEquals(1, bridge.syncCalls)
        assertEquals("sync-secret", bridge.lastSyncPassword)
        composeRule.onNodeWithTag("sync-status").performScrollTo().assertIsDisplayed()
    }

    @Test
    fun syncErrorShowsMessage() {
        val bridge = configuredBridge().apply {
            syncError = CoreException.Sync("同步密码错误或远端文件已损坏")
        }
        val state = state(bridge, InMemorySecureStorage("wrong"))
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        openSettingsGroup("同步")
        click("sync-now")

        composeRule.onNodeWithTag("sync-error").performScrollTo().assertIsDisplayed()
    }

    @Test
    fun changesDoNotTriggerAutomaticSync() {
        val bridge = configuredBridge()
        val state = state(bridge, InMemorySecureStorage("sync-secret"))

        state.saveSyncSettings(
            "https://dav.example/root",
            "alice",
            "app-secret",
            defaultItems(),
        )
        state.saveSkill("共享", "设备")
        state.saveSystemPrompt("提示")

        assertEquals(0, bridge.syncCalls)
    }

    @Test
    fun uploadAndDownloadButtonsUseManualModes() {
        val bridge = configuredBridge()
        val state = state(bridge, InMemorySecureStorage("sync-secret"))
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        openSettingsGroup("同步")
        click("sync-upload")
        assertEquals("upload", bridge.lastSyncMode)
        click("sync-download")
        assertEquals("download", bridge.lastSyncMode)
    }

    @Test
    fun skillAndSystemPromptEditorsSaveAndReset() {
        val bridge = FakeCoreBridge()
        val state = state(bridge)
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        openSettingsGroup("对话与记忆")
        replace("shared-skill-input", "新的共享规则")
        click("save-shared-skill")
        assertEquals("新的共享规则" to "默认设备控制规则", bridge.savedSkill)
        replace("skill-input", "新的设备规则")
        click("save-device-skill")
        assertEquals("新的共享规则" to "新的设备规则", bridge.savedSkill)

        click("reset-shared-skill")
        assertEquals("" to "新的设备规则", bridge.savedSkill)
        click("reset-device-skill")
        assertEquals("默认共享控制规则" to "", bridge.savedSkill)

        replace("system-prompt-input", "新的系统提示")
        click("save-system-prompt")
        assertEquals("新的系统提示", bridge.savedSystemPrompt)

        click("reset-system-prompt")
        assertEquals("", bridge.savedSystemPrompt)
    }

    @Test
    fun syncItemCheckboxesPersistIncludingSessionRecords() {
        val bridge = FakeCoreBridge()
        val state = state(bridge)
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        openSettingsGroup("同步")
        composeRule.onNodeWithTag("sync-item-sessions").performScrollTo().assertIsEnabled()
        click("sync-item-skill")
        click("sync-item-personas")
        click("sync-item-sessions")
        click("sync-item-model_config")
        click("webdav-save")

        assertFalse(bridge.syncSettings.items.skill)
        assertTrue(bridge.syncSettings.items.systemPrompt)
        assertTrue(bridge.syncSettings.items.personas)
        assertTrue(bridge.syncSettings.items.sessions)
        assertTrue(bridge.syncSettings.items.modelConfig)
    }

    @Test
    fun syncNowSavesUnsavedWebDavFormBeforeSyncing() {
        val bridge = FakeCoreBridge()
        val storage = InMemorySecureStorage()
        val state = state(bridge, storage)
        composeRule.setContent { PulseMuseApp(state, FakeBluetoothPermissionUi(), FakeSoundPermissionUi()) }

        openSettingsGroup("同步")
        type("webdav-url", "https://dav.example/new")
        type("webdav-username", "bob")
        type("webdav-app-password", "app-new")
        type("sync-password", "sync-new")
        click("sync-now")

        assertEquals("https://dav.example/new", bridge.syncSettings.url)
        assertEquals("bob", bridge.syncSettings.username)
        assertEquals("app-new", bridge.syncSettings.appPassword)
        assertEquals("sync-new", storage.readSyncPassword())
        assertEquals(1, bridge.syncCalls)
        assertEquals("sync-new", bridge.lastSyncPassword)
    }

    @Test
    fun aiDataChangesDoNotTriggerAutomaticSync() {
        val bridge = configuredBridge()
        val state = state(bridge, InMemorySecureStorage("sync-secret"))

        state.ai.saveProvider(null, "供应商", "https://api.example/v1", "key", listOf("model"))
        state.ai.savePersona(null, "人设", "内容", "")
        state.ai.createSession("会话", 1, null, 1)

        assertEquals(0, bridge.syncCalls)
    }
}
