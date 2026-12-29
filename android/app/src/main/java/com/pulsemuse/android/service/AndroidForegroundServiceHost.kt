package com.pulsemuse.android.service

import android.content.Context
import com.pulsemuse.core.ForegroundServiceHost

/** Starts/stops the foreground service when the Rust core reports active control. */
class AndroidForegroundServiceHost(private val context: Context) : ForegroundServiceHost {
    override fun setForegroundService(active: Boolean) {
        runCatching {
            if (active) {
                DeviceControlService.start(context)
            } else {
                DeviceControlService.stop(context)
            }
        }
    }
}
