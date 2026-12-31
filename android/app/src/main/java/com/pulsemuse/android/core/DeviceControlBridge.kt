package com.pulsemuse.android.core

import com.pulsemuse.android.WaveStepSpec
import com.pulsemuse.core.AndroidControl
import com.pulsemuse.core.ControlSnapshot
import com.pulsemuse.core.ServiceSnapshot
import com.pulsemuse.core.WaveStepInput

/** Kotlin seam over the Rust AndroidControl object; tests substitute a fake. */
interface DeviceControlBridge {
    fun snapshot(): ControlSnapshot
    fun setIntensity(percent: Int): Int
    fun stop()
    fun connectDevice(address: String?, name: String, kind: String)
    fun reconnect()
    fun disconnect()
    fun setMode(mode: Int)
    fun setHeat(on: Boolean)
    fun startWave(steps: List<WaveStepSpec>, loop: Boolean)
    fun stopWave()
    fun setSound(on: Boolean)
    fun setSensitivity(value: Double): Double
    fun initService(configPath: String): ServiceSnapshot
    fun serviceSnapshot(): ServiceSnapshot
    fun setService(
        enabled: Boolean,
        port: Int?,
        apiKey: String?,
        listen: String?,
    ): ServiceSnapshot
    fun stopService(): ServiceSnapshot
    fun shutdown()
}

class UniffiDeviceControlBridge(private val control: AndroidControl) : DeviceControlBridge {
    override fun snapshot(): ControlSnapshot = control.snapshot()

    override fun setIntensity(percent: Int): Int =
        control.setIntensity(percent.toLong()).toInt()

    override fun stop() {
        control.stop()
    }

    override fun connectDevice(address: String?, name: String, kind: String) {
        control.connectDevice(address, name, kind)
    }

    override fun reconnect() {
        control.reconnect()
    }

    override fun disconnect() {
        control.disconnect()
    }

    override fun setMode(mode: Int) {
        control.setMode(mode.toLong())
    }

    override fun setHeat(on: Boolean) {
        control.setHeat(on)
    }

    override fun startWave(steps: List<WaveStepSpec>, loop: Boolean) {
        control.startWave(
            steps.map { WaveStepInput(it.strength, it.seconds) },
            loop,
        )
    }

    override fun stopWave() {
        control.stopWave()
    }

    override fun setSound(on: Boolean) {
        control.setSound(on)
    }

    override fun setSensitivity(value: Double): Double = control.setSensitivity(value)

    override fun initService(configPath: String): ServiceSnapshot = control.initService(configPath)

    override fun serviceSnapshot(): ServiceSnapshot = control.serviceSnapshot()

    override fun setService(
        enabled: Boolean,
        port: Int?,
        apiKey: String?,
        listen: String?,
    ): ServiceSnapshot = control.setService(enabled, port, apiKey, listen)

    override fun stopService(): ServiceSnapshot = control.stopService()

    override fun shutdown() {
        control.shutdown()
    }
}
