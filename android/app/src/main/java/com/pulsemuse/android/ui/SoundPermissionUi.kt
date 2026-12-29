package com.pulsemuse.android.ui

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.projection.MediaProjectionManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat

data class SoundConsentResult(val resultCode: Int, val data: Intent?)

/** UI seam for MediaProjection system-audio consent; tests substitute a fake. */
interface SoundPermissionUi {
    fun requestConsent(onResult: (SoundConsentResult) -> Unit)
}

@Composable
fun rememberSoundPermissionUi(): SoundPermissionUi {
    val context = LocalContext.current
    var pending by remember { mutableStateOf<((SoundConsentResult) -> Unit)?>(null) }
    val projectionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.StartActivityForResult(),
    ) { result ->
        val callback = pending
        pending = null
        callback?.invoke(SoundConsentResult(result.resultCode, result.data))
    }
    val audioPermissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        val callback = pending
        if (!granted) {
            pending = null
            callback?.invoke(SoundConsentResult(Activity.RESULT_CANCELED, null))
            return@rememberLauncherForActivityResult
        }
        val manager = context.getSystemService(Context.MEDIA_PROJECTION_SERVICE)
            as? MediaProjectionManager
        if (manager == null) {
            pending = null
            callback?.invoke(SoundConsentResult(Activity.RESULT_CANCELED, null))
            return@rememberLauncherForActivityResult
        }
        projectionLauncher.launch(manager.createScreenCaptureIntent())
    }
    return remember(projectionLauncher, audioPermissionLauncher) {
        object : SoundPermissionUi {
            override fun requestConsent(onResult: (SoundConsentResult) -> Unit) {
                val manager = context.getSystemService(Context.MEDIA_PROJECTION_SERVICE)
                    as? MediaProjectionManager
                if (manager == null) {
                    onResult(SoundConsentResult(Activity.RESULT_CANCELED, null))
                    return
                }
                pending = onResult
                val audioGranted = ContextCompat.checkSelfPermission(
                    context,
                    Manifest.permission.RECORD_AUDIO,
                ) == PackageManager.PERMISSION_GRANTED
                if (audioGranted) {
                    projectionLauncher.launch(manager.createScreenCaptureIntent())
                } else {
                    audioPermissionLauncher.launch(Manifest.permission.RECORD_AUDIO)
                }
            }
        }
    }
}
