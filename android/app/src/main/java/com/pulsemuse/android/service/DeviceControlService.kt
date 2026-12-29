package com.pulsemuse.android.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import com.pulsemuse.android.MainActivity
import com.pulsemuse.android.R

/**
 * Keeps the process alive while TF-ROCK is connected/controlling, shows a
 * persistent notification with current status and a stop action.
 */
class DeviceControlService : Service() {
    private var mediaProjectionRequested = false
    private val handler = Handler(Looper.getMainLooper())
    private val updater = object : Runnable {
        override fun run() {
            updateNotification()
            handler.postDelayed(this, 1000)
        }
    }

    override fun onCreate() {
        super.onCreate()
        createChannel()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            DeviceControlRuntime.stopAction?.invoke()
            updateNotification("已停止")
            return START_NOT_STICKY
        }
        if (intent?.hasExtra(EXTRA_MEDIA_PROJECTION) == true) {
            mediaProjectionRequested = intent.getBooleanExtra(EXTRA_MEDIA_PROJECTION, false)
        }
        startForegroundCompat()
        DeviceControlRuntime.foregroundStarted?.invoke()
        handler.removeCallbacks(updater)
        handler.postDelayed(updater, 1000)
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        handler.removeCallbacks(updater)
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun currentStatus(): String =
        DeviceControlRuntime.statusProvider?.invoke() ?: "设备控制运行中"

    private fun startForegroundCompat() {
        val notification = buildNotification(currentStatus())
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            var types = ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE
            if (mediaProjectionRequested) {
                types = types or ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION
            }
            startForeground(NOTIFICATION_ID, notification, types)
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    private fun updateNotification(overrideText: String? = null) {
        val manager = getSystemService(NotificationManager::class.java) ?: return
        manager.notify(NOTIFICATION_ID, buildNotification(overrideText ?: currentStatus()))
    }

    private fun buildNotification(text: String): Notification {
        val openIntent = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val stopIntent = PendingIntent.getService(
            this,
            1,
            Intent(this, DeviceControlService::class.java).setAction(ACTION_STOP),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle("PulseMuse 设备控制")
            .setContentText(text)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(openIntent)
            .addAction(0, "停止", stopIntent)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .build()
    }

    private fun createChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "设备控制",
                NotificationManager.IMPORTANCE_LOW,
            ).apply {
                description = "TF-ROCK 连接与震动控制"
                setShowBadge(false)
            }
            getSystemService(NotificationManager::class.java)?.createNotificationChannel(channel)
        }
    }

    companion object {
        const val CHANNEL_ID = "device_control"
        const val NOTIFICATION_ID = 1001
        const val ACTION_STOP = "com.pulsemuse.android.action.STOP_DEVICE"
        const val EXTRA_MEDIA_PROJECTION = "media_projection"

        fun start(context: Context, mediaProjection: Boolean = false) {
            val intent = Intent(context, DeviceControlService::class.java)
            if (mediaProjection) {
                intent.putExtra(EXTRA_MEDIA_PROJECTION, true)
            }
            ContextCompat.startForegroundService(context, intent)
        }

        fun stop(context: Context) {
            context.stopService(Intent(context, DeviceControlService::class.java))
        }
    }
}
