package com.pulsemuse.android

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
class SessionCardsStateTest {
    @Test
    fun createsMultipleSessionsWithOpeningAndSwitchesBetweenThem() {
        val bridge = FakeCoreBridge()
        val state = AiState(bridge)

        assertTrue(state.createSession("会话一", 1, 1, 1))
        assertEquals(1L, state.activeSessionId)
        assertEquals("会话一", state.snapshot.sessions.single().name)
        assertEquals(1L, state.snapshot.sessions.single().worldbookId)
        assertEquals("幻想世界", state.snapshot.sessions.single().worldbookName)
        assertEquals(1, state.messages.size)
        assertTrue(state.messages[0].isOpening)
        assertEquals("开场白", state.messages[0].content)

        assertTrue(state.createSession("会话二", 1, null, 1))
        assertEquals(2L, state.activeSessionId)
        assertNull(state.snapshot.sessions.last().worldbookId)
        assertEquals(2, state.snapshot.sessions.size)

        state.selectSession(1L)
        assertEquals(1L, state.activeSessionId)
        assertEquals("开场白", state.messages.single().content)

        assertTrue(state.renameSession(1L, "改名会话"))
        assertEquals("改名会话", state.snapshot.sessions.first().name)
        assertNull(state.sessionError)

        assertTrue(state.deleteSession(1L))
        assertEquals(2L, state.activeSessionId)
        assertEquals(1, state.snapshot.sessions.size)

        assertTrue(state.deleteSession(2L))
        assertNull(state.activeSessionId)
        assertTrue(state.messages.isEmpty())
    }

    @Test
    fun sessionCreationRequiresPersonaAndUserCard() {
        val bridge = FakeCoreBridge()
        val state = AiState(bridge)

        assertFalse(state.createSession("缺主角卡", 1, null, 999))
        assertNotNull(state.sessionError)
        assertTrue(state.snapshot.sessions.isEmpty())

        assertFalse(state.createSession("缺人设", 999, null, 1))
        assertNotNull(state.sessionError)
        assertTrue(state.snapshot.sessions.isEmpty())
    }

    @Test
    fun renameRejectsBlankNameAndKeepsOldName() {
        val bridge = FakeCoreBridge()
        val state = AiState(bridge)
        assertTrue(state.createSession("原名", 1, null, 1))

        assertFalse(state.renameSession(1L, "   "))
        assertNotNull(state.sessionError)
        assertEquals("原名", state.snapshot.sessions.single().name)
    }

    @Test
    fun roleLibraryManagesPersonasWorldbooksAndUserCards() {
        val bridge = FakeCoreBridge()
        val state = AiState(bridge)

        assertTrue(state.savePersona(null, "女仆", "你是女仆。", "欢迎回来。"))
        val persona = state.snapshot.personas.last()
        assertEquals("女仆", persona.name)
        assertEquals("欢迎回来。", persona.opening)

        assertTrue(state.savePersona(persona.id, "女仆改", "更新人设。", "新开场。"))
        assertEquals("女仆改", state.snapshot.personas.last().name)
        assertEquals("新开场。", state.snapshot.personas.last().opening)

        assertTrue(state.saveWorldbook(null, "学园", "海边学园。"))
        val worldbook = state.snapshot.worldbooks.last()
        assertTrue(state.saveWorldbook(worldbook.id, "学园改", "更新世界。"))
        assertEquals("更新世界。", state.snapshot.worldbooks.last().content)

        assertTrue(state.saveUserCard(null, "主角", "普通学生。"))
        val userCard = state.snapshot.userCards.last()
        assertTrue(state.saveUserCard(userCard.id, "主角改", "更新主角。"))
        assertEquals("更新主角。", state.snapshot.userCards.last().content)

        assertFalse(state.savePersona(null, "", "内容", ""))
        assertNotNull(state.libraryError)

        assertTrue(state.createSession("引用会话", persona.id, worldbook.id, userCard.id))
        assertFalse(state.deletePersona(persona.id))
        assertNotNull(state.libraryError)
        assertFalse(state.deleteWorldbook(worldbook.id))
        assertFalse(state.deleteUserCard(userCard.id))

        assertTrue(state.deleteSession(1L))
        assertTrue(state.deletePersona(persona.id))
        assertTrue(state.deleteWorldbook(worldbook.id))
        assertTrue(state.deleteUserCard(userCard.id))
        assertTrue(state.snapshot.personas.none { it.id == persona.id })
        assertTrue(state.snapshot.worldbooks.none { it.id == worldbook.id })
        assertTrue(state.snapshot.userCards.none { it.id == userCard.id })
    }
}
