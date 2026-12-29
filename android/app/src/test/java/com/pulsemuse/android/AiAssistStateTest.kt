package com.pulsemuse.android

import kotlinx.coroutines.runBlocking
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
class AiAssistStateTest {
    @Test
    fun assistWriteStoresPreviewAndSavesGeneratedPersona() {
        val bridge = FakeCoreBridge()
        val state = AiState(bridge)
        bridge.ai.assistReplyName = "星野"
        bridge.ai.assistReplyContent = "你是星野。"

        val result = runBlocking { state.assistWrite("persona", "", "", "写一个温柔的女仆") }

        assertNotNull(result)
        assertEquals("星野", result!!.name)
        assertEquals("你是星野。", result.content)
        assertEquals("persona", bridge.ai.assistCalls.single().kind)
        assertEquals("写一个温柔的女仆", bridge.ai.assistCalls.single().request)
        assertNull(state.assistError)
        assertFalse(state.assistGenerating)
        assertEquals(result, state.assistResult)

        assertTrue(state.savePersona(null, result.name, result.content, "欢迎回来。"))
        assertTrue(
            state.snapshot.personas.any {
                it.name == "星野" && it.content == "你是星野。" && it.opening == "欢迎回来。"
            },
        )
    }

    @Test
    fun assistWriteFailureShowsErrorAndKeepsNoResult() {
        val bridge = FakeCoreBridge()
        val state = AiState(bridge)
        bridge.ai.failAssist = true

        val result = runBlocking { state.assistWrite("worldbook", "旧世界", "旧内容", "润色") }

        assertNull(result)
        assertNull(state.assistResult)
        assertEquals("AI 辅助写卡失败", state.assistError)
        assertFalse(state.assistGenerating)
    }

    @Test
    fun failedRegenerationClearsPreviousPreview() {
        val bridge = FakeCoreBridge()
        val state = AiState(bridge)
        bridge.ai.assistReplyName = "星野"
        bridge.ai.assistReplyContent = "你是星野。"
        runBlocking { state.assistWrite("persona", "", "", "写一个温柔的女仆") }
        assertNotNull(state.assistResult)

        bridge.ai.failAssist = true
        val result = runBlocking { state.assistWrite("persona", "", "", "再写一个") }

        assertNull(result)
        assertNull(state.assistResult)
        assertEquals("AI 辅助写卡失败", state.assistError)
    }
}
