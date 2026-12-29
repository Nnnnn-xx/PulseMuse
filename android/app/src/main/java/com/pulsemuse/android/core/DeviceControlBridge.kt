package com.pulsemuse.android.core

import com.pulsemuse.core.AndroidControl
import com.pulsemuse.core.ControlSnapshot

/** Kotlin seam over the Rust AndroidControl object; tests substitute a fake. */
interface DeviceControlBridge {
    fun snapshot(): ControlSnapshot
    fun setIntensity(percent: Int)
    fun stop()
    fun connectDevice(address: String?, name: String)
    fun reconnect()
    fun setSound(on: Boolean)
    fun setSensitivity(value: Double): Double
    fun shutdown()
}

class UniffiDeviceControlBridge(private val control: AndroidControl) : DeviceControlBridge {
    override fun snapshot(): ControlSnapshot = control.snapshot()

    override fun setIntensity(percent: Int) {
        control.setIntensity(percent.coerceIn(0, 100).toUByte())
    }

    override fun stop() {
        control.stop()
    }

    override fun connectDevice(address: String?, name: String) {
        control.connectDevice(address, name)
    }

    override fun reconnect() {
        control.reconnect()
    }

    override fun setSound(on: Boolean) {
        control.setSound(on)
    }

    override fun setSensitivity(value: Double): Double =
        control.setSensitivity(value.coerceIn(0.0, 100.0))

    override fun shutdown() {
        control.shutdown()
    }
}
