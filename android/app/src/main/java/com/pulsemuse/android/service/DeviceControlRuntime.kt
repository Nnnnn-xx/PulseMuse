package com.pulsemuse.android.service

/** Process-wide hooks the foreground service uses for its stop action and status text. */
object DeviceControlRuntime {
    @Volatile
    var stopAction: (() -> Unit)? = null

    @Volatile
    var statusProvider: (() -> String)? = null
}
