package com.pulsemuse.android

import android.Manifest
import com.pulsemuse.android.ble.BlePermissions
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class BlePermissionsTest {
    @Test
    fun android10And11RequireFineLocation() {
        listOf(29, 30).forEach { sdk ->
            val permissions = BlePermissions.requiredPermissions(sdk)
            assertTrue(permissions.contains(Manifest.permission.ACCESS_FINE_LOCATION))
            assertFalse(permissions.contains(Manifest.permission.BLUETOOTH_SCAN))
            assertFalse(permissions.contains(Manifest.permission.BLUETOOTH_CONNECT))
            assertFalse(permissions.contains(Manifest.permission.POST_NOTIFICATIONS))
        }
    }

    @Test
    fun android12RequiresBluetoothScanAndConnect() {
        listOf(31, 32).forEach { sdk ->
            val permissions = BlePermissions.requiredPermissions(sdk)
            assertTrue(permissions.contains(Manifest.permission.BLUETOOTH_SCAN))
            assertTrue(permissions.contains(Manifest.permission.BLUETOOTH_CONNECT))
            assertFalse(permissions.contains(Manifest.permission.ACCESS_FINE_LOCATION))
            assertFalse(permissions.contains(Manifest.permission.POST_NOTIFICATIONS))
        }
    }

    @Test
    fun android13AlsoRequestsNotificationPermission() {
        val permissions = BlePermissions.requiredPermissions(33)
        assertTrue(permissions.contains(Manifest.permission.BLUETOOTH_SCAN))
        assertTrue(permissions.contains(Manifest.permission.BLUETOOTH_CONNECT))
        assertTrue(permissions.contains(Manifest.permission.POST_NOTIFICATIONS))
    }

    @Test
    fun explanationCoversBluetoothAndNotificationUse() {
        assertTrue(BlePermissions.EXPLANATION.contains("蓝牙"))
        assertTrue(BlePermissions.EXPLANATION.contains("通知"))
    }
}
