package com.pulsemuse.android.ble

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.content.ContextCompat

/** Runtime Bluetooth/notification permissions required before scanning or connecting. */
object BlePermissions {
    const val EXPLANATION =
        "PulseMuse 需要蓝牙权限来扫描并连接 TF-ROCK 设备，并在锁屏或切到后台时保持连接与控制。" +
            "Android 13 及以上还需要通知权限，用于显示带停止按钮的前台服务通知。"

    fun blePermissions(sdkInt: Int = Build.VERSION.SDK_INT): List<String> {
        val permissions = mutableListOf<String>()
        if (sdkInt >= Build.VERSION_CODES.S) {
            permissions += Manifest.permission.BLUETOOTH_SCAN
            permissions += Manifest.permission.BLUETOOTH_CONNECT
        } else {
            permissions += Manifest.permission.ACCESS_FINE_LOCATION
        }
        return permissions
    }

    fun notificationPermissions(sdkInt: Int = Build.VERSION.SDK_INT): List<String> =
        if (sdkInt >= Build.VERSION_CODES.TIRAMISU) {
            listOf(Manifest.permission.POST_NOTIFICATIONS)
        } else {
            emptyList()
        }

    fun requiredPermissions(sdkInt: Int = Build.VERSION.SDK_INT): List<String> =
        blePermissions(sdkInt) + notificationPermissions(sdkInt)

    fun missingPermissions(context: Context, sdkInt: Int = Build.VERSION.SDK_INT): List<String> =
        requiredPermissions(sdkInt).filter {
            ContextCompat.checkSelfPermission(context, it) != PackageManager.PERMISSION_GRANTED
        }

    fun hasBlePermissions(context: Context, sdkInt: Int = Build.VERSION.SDK_INT): Boolean =
        blePermissions(sdkInt).all {
            ContextCompat.checkSelfPermission(context, it) == PackageManager.PERMISSION_GRANTED
        }
}
