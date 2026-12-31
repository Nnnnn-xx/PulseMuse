package com.pulsemuse.android

import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextReplacement
import com.pulsemuse.android.ui.ServiceScreen
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ServiceScreenTest {
    @get:Rule
    val composeRule = createComposeRule()

    @Test
    fun serviceFormStartsAndDisplaysUrls() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        controller.initService()
        val state = AppState(FakeCoreBridge(), controller)
        bridge.serviceSetHandler = { call ->
            val port = call.port ?: 8765
            val listen = call.listen ?: "127.0.0.1"
            val host = if (listen == "0.0.0.0") "192.168.1.5" else "127.0.0.1"
            bridge.serviceValue.copy(
                enabled = call.enabled,
                port = port,
                listen = listen,
                key = call.apiKey ?: bridge.serviceValue.key,
                error = null,
                urls = if (call.enabled) listOf("http://$host:$port") else emptyList(),
            )
        }
        composeRule.setContent { ServiceScreen(state) }

        composeRule.onNodeWithText("接口服务").assertIsDisplayed()
        composeRule.onNodeWithTag("service-port-input").performScrollTo().performTextReplacement("9000")
        composeRule.waitForIdle()
        composeRule.onNodeWithTag("service-prompt").performScrollTo()
            .assertTextContains("http://127.0.0.1:9000", substring = true)
        composeRule.onNodeWithTag("service-prompt").assertTextContains("25-100", substring = true)
        composeRule.onNodeWithTag("service-prompt")
            .assertTextContains("单次持续至少 30 秒", substring = true)
        composeRule.onNodeWithTag("service-listen-all").performScrollTo().performClick()
        composeRule.onNodeWithTag("service-gen-key").performScrollTo().performClick()
        composeRule.onNodeWithTag("service-toggle").performScrollTo().performClick()
        composeRule.waitForIdle()

        val call = bridge.serviceCalls.last()
        assertEquals(true, call.enabled)
        assertEquals(9000, call.port)
        assertEquals("0.0.0.0", call.listen)
        assertEquals(24, call.apiKey?.length)
        composeRule.onNodeWithTag("service-live").assertExists()
        composeRule.onNodeWithText("http://192.168.1.5:9000").assertExists()
        composeRule.onNodeWithText("http://192.168.1.5:9000/mcp").assertExists()
    }

    @Test
    fun serviceStopsAndHidesUrls() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        controller.initService()
        val state = AppState(FakeCoreBridge(), controller)
        composeRule.setContent { ServiceScreen(state) }

        composeRule.onNodeWithTag("service-toggle").performScrollTo().performClick()
        composeRule.waitForIdle()
        composeRule.onNodeWithTag("service-live").assertExists()

        composeRule.onNodeWithTag("service-toggle").performScrollTo().performClick()
        composeRule.waitForIdle()
        assertEquals(listOf(true, false), bridge.serviceCalls.map { it.enabled })
        composeRule.onNodeWithTag("service-live").assertDoesNotExist()
        composeRule.onNodeWithText("服务运行中").assertDoesNotExist()
    }

    @Test
    fun invalidPortShowsLocalErrorWithoutCallingBridge() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        controller.initService()
        val state = AppState(FakeCoreBridge(), controller)
        composeRule.setContent { ServiceScreen(state) }

        composeRule.onNodeWithTag("service-port-input").performScrollTo().performTextReplacement("0")
        composeRule.onNodeWithTag("service-toggle").performScrollTo().performClick()
        composeRule.waitForIdle()

        assertEquals(emptyList<ServiceCall>(), bridge.serviceCalls)
        composeRule.onNodeWithText("端口必须是 1–65535 的整数").assertExists()
    }

    @Test
    fun backendErrorIsDisplayed() {
        val bridge = FakeDeviceControlBridge()
        val controller = testDeviceController(bridge = bridge)
        controller.initService()
        val state = AppState(FakeCoreBridge(), controller)
        bridge.serviceSetHandler = { call ->
            bridge.serviceValue.copy(
                enabled = false,
                error = "无法监听端口 ${call.port}：地址已占用",
                urls = emptyList(),
            )
        }
        composeRule.setContent { ServiceScreen(state) }

        composeRule.onNodeWithTag("service-toggle").performScrollTo().performClick()
        composeRule.waitForIdle()

        composeRule.onNodeWithText("无法监听端口 8765：地址已占用").assertExists()

        // 用户修正输入后应清除后端错误提示。
        composeRule.onNodeWithTag("service-key-input").performScrollTo().performTextReplacement("valid-key-1234567890")
        composeRule.onNodeWithText("无法监听端口 8765：地址已占用").assertDoesNotExist()
    }
}
