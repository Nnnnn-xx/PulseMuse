package com.pulsemuse.android

import android.app.Application
import android.app.Notification
import android.app.NotificationManager
import android.content.Intent
import com.pulsemuse.android.service.AndroidForegroundServiceHost
import com.pulsemuse.android.service.DeviceControlRuntime
import com.pulsemuse.android.service.DeviceControlService
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class DeviceControlServiceTest {
    @After
    fun tearDown() {
        DeviceControlRuntime.stopAction = null
        DeviceControlRuntime.statusProvider = null
    }

    @Test
    fun notificationShowsStatusAndStopAction() {
        val context = RuntimeEnvironment.getApplication()
        DeviceControlRuntime.statusProvider = { "TF-ROCK · 震动中 · 强度 50 / 100" }
        var stops = 0
        DeviceControlRuntime.stopAction = { stops++ }

        val service = Robolectric.buildService(DeviceControlService::class.java).create().get()
        service.onStartCommand(Intent(context, DeviceControlService::class.java), 0, 1)

        val manager = context.getSystemService(NotificationManager::class.java)
        val notification = shadowOf(manager).allNotifications.last()
        assertEquals(
            "TF-ROCK · 震动中 · 强度 50 / 100",
            notification.extras.getString(Notification.EXTRA_TEXT),
        )
        assertTrue(notification.flags and Notification.FLAG_ONGOING_EVENT != 0)
        assertNotNull(notification.actions)
        assertEquals("停止", notification.actions.first().title)

        service.onStartCommand(
            Intent(context, DeviceControlService::class.java).setAction(DeviceControlService.ACTION_STOP),
            0,
            2,
        )
        assertEquals(1, stops)
        val updated = shadowOf(manager).allNotifications.last()
        assertEquals("已停止", updated.extras.getString(Notification.EXTRA_TEXT))
    }

    @Test
    fun hostStartsAndStopsForegroundService() {
        val application = RuntimeEnvironment.getApplication()
        val host = AndroidForegroundServiceHost(application)

        host.setForegroundService(true)
        val started = shadowOf(application as Application).nextStartedService
        assertEquals(DeviceControlService::class.java.name, started.component?.className)

        host.setForegroundService(false)
        val stopped = shadowOf(application).nextStoppedService
        assertEquals(DeviceControlService::class.java.name, stopped.component?.className)
    }
}
