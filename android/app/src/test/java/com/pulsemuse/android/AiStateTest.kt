package com.pulsemuse.android

import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class AiStateTest {
    @Test
    fun modelConfigCrudAndRolesFlowThroughBridge() {
        val bridge = FakeCoreBridge()
        val state = AiState(bridge)

        assertTrue(state.saveProvider(null, "供应商", "http://127.0.0.1:9/v1", "sk-secret", listOf("m1", "m2")))
        assertEquals(1, state.snapshot.providers.size)
        assertEquals("sk-secret", state.snapshot.providers[0].apiKey)
        assertEquals(2, state.snapshot.models.size)
        assertEquals("sk-secret", bridge.ai.savedProviders.single().apiKey)

        val modelId = state.snapshot.models[0].id
        assertTrue(state.setRole("chat", modelId, "medium"))
        assertEquals(modelId, state.snapshot.roles.chat.modelId)
        assertEquals("medium", state.snapshot.roles.chat.reasoningEffort)
        assertTrue(bridge.ai.rolesJsonCalls.single().contains("\"reasoning_effort\":\"medium\""))

        assertTrue(state.removeModel(state.snapshot.models[1].id))
        assertEquals(1, state.snapshot.models.size)

        assertTrue(state.deleteProvider(state.snapshot.providers[0].id))
        assertTrue(state.snapshot.providers.isEmpty())
        assertTrue(state.snapshot.models.isEmpty())
        assertNull(state.snapshot.roles.chat.modelId)
    }

    @Test
    fun pendingMemoryScheduleDoesNotBlockSending() {
        val bridge = FakeCoreBridge()
        bridge.ai.memoryScheduleOverride = JSONObject()
            .put("session_id", 1)
            .put("state", "pending")
            .put("pending", true)
            .put("processed_layers", 52)
            .put("total_layers", 54)
            .put("unprocessed_layers", 2)
            .put("auto_interval_layers", 2)
            .put("auto_ref_layers", 3)
            .put("last_error", JSONObject.NULL)
            .toString()
        val state = AiState(bridge)
        state.createDefaultSession()
        state.loadMemoryTables()

        assertTrue(state.memoryPending)
        assertFalse(state.memoryBusy)

        runBlocking { state.sendMessage("你好") }

        assertEquals(1, bridge.ai.sentMessages.size)
    }

    @Test
    fun chatStreamsEventsAndPersistsMessages() {
        val bridge = FakeCoreBridge()
        val state = AiState(bridge)
        state.createDefaultSession()
        assertEquals(1L, state.activeSessionId)
        assertEquals(1, state.messages.size)
        assertTrue(state.messages[0].isOpening)

        var observedStreaming: String? = null
        bridge.ai.onSend = { _, _, _ ->
            bridge.ai.emit("""{"type":"delta","content":"你好"}""")
            observedStreaming = state.streamingText
        }

        runBlocking { state.sendMessage("你好") }

        assertEquals("你好", observedStreaming)
        assertFalse(state.isStreaming)
        assertNull(state.streamingText)
        assertNull(state.chatError)
        val messages = state.messages
        assertEquals(3, messages.size)
        assertEquals("user", messages[1].role)
        assertEquals("你好", messages[1].content)
        assertEquals("assistant", messages[2].role)
        assertEquals("你好，世界", messages[2].content)
        assertEquals("你好", bridge.ai.sentMessages.single().text)
    }

    @Test
    fun chatFailureShowsErrorAndStopsStreaming() {
        val bridge = FakeCoreBridge()
        val state = AiState(bridge)
        state.createDefaultSession()
        bridge.ai.failSend = true

        runBlocking { state.sendMessage("你好") }

        assertNotNull(state.chatError)
        assertFalse(state.isStreaming)
        assertNull(state.streamingText)
        assertEquals(1, state.messages.size)
    }

    @Test
    fun controlAppliedEventRefreshesDeviceState() {
        val bridge = FakeCoreBridge()
        var refreshes = 0
        val state = AiState(bridge) { refreshes++ }
        state.createDefaultSession()

        bridge.ai.emit(
            """{"type":"control_applied","session_id":1,"request_id":"r1","action":"vibrate","result":{"ok":true}}""",
        )

        assertEquals(1, refreshes)
    }

    @Test
    fun fetchModelsFailureShowsError() {
        val bridge = FakeCoreBridge()
        val state = AiState(bridge)
        bridge.ai.failFetch = true

        val models = runBlocking { state.fetchModels("http://127.0.0.1:9/v1", "sk") }

        assertNull(models)
        assertNotNull(state.fetchError)
    }
}
