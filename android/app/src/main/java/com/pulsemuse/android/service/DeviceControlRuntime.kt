package com.pulsemuse.android.service

/** Process-wide hooks the foreground service uses for its stop action and status text. */
object DeviceControlRuntime {
    @Volatile
    var stopAction: (() -> Unit)? = null

    @Volatile
    var statusProvider: (() -> String)? = null

    /** Invoked once the foreground service has called startForeground(). */
    @Volatile
    var foregroundStarted: (() -> Unit)? = null
}
