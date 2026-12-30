package com.pulsemuse.android

import android.Manifest
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import com.pulsemuse.android.service.DeviceControlService
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ManifestPermissionsTest {
    @Test
    fun appRequestsInternetPermissionForModelProviders() {
        val context = RuntimeEnvironment.getApplication()
        val info = context.packageManager.getPackageInfo(
            context.packageName,
            PackageManager.GET_PERMISSIONS,
        )
        val permissions = info.requestedPermissions?.toList().orEmpty()
        assertTrue(permissions.contains(Manifest.permission.INTERNET))
    }

    @Test
    fun manifestDeclaresReleasePermissionsAndForegroundServiceTypes() {
        val context = RuntimeEnvironment.getApplication()
        val info = context.packageManager.getPackageInfo(
            context.packageName,
            PackageManager.GET_PERMISSIONS or PackageManager.GET_SERVICES,
        )
        val permissions = info.requestedPermissions?.toList().orEmpty()
        listOf(
            Manifest.permission.BLUETOOTH_SCAN,
            Manifest.permission.BLUETOOTH_CONNECT,
            Manifest.permission.POST_NOTIFICATIONS,
            Manifest.permission.FOREGROUND_SERVICE,
            Manifest.permission.FOREGROUND_SERVICE_CONNECTED_DEVICE,
            Manifest.permission.FOREGROUND_SERVICE_MEDIA_PROJECTION,
        ).forEach { permission ->
            assertTrue("missing permission $permission", permissions.contains(permission))
        }

        val service = info.services?.firstOrNull {
            it.name == DeviceControlService::class.java.name
        }
        assertNotNull("DeviceControlService must be declared", service)
        val expectedTypes = ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE or
            ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION
        assertTrue(
            "foregroundServiceType must include connectedDevice and mediaProjection",
            service!!.foregroundServiceType and expectedTypes == expectedTypes,
        )
    }

    @Test
    fun manifestRequestsRecordAudioForPlaybackCapture() {
        val context = RuntimeEnvironment.getApplication()
        val info = context.packageManager.getPackageInfo(
            context.packageName,
            PackageManager.GET_PERMISSIONS,
        )
        val permissions = info.requestedPermissions?.toList().orEmpty()
        assertTrue(
            "RECORD_AUDIO is required for AudioPlaybackCapture",
            permissions.contains(Manifest.permission.RECORD_AUDIO),
        )
    }
}
