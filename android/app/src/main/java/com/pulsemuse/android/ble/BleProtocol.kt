package com.pulsemuse.android.ble

import com.pulsemuse.core.BleStatus
import com.pulsemuse.core.tfrockBuildCommand
import com.pulsemuse.core.tfrockParseStatus
import java.util.UUID

/** TF-ROCK GATT UUIDs and command constants; frame codec lives in the Rust core. */
object BleProtocol {
    val CHAR_STATUS_READ: UUID = UUID.fromString("0000ffb4-0000-1000-8000-00805f9b34fb")
    val CHAR_COMMAND: UUID = UUID.fromString("0000ffb5-0000-1000-8000-00805f9b34fb")
    val CHAR_STREAM: UUID = UUID.fromString("0000ffb7-0000-1000-8000-00805f9b34fb")
    val CHAR_NOTIFY: UUID = UUID.fromString("0000ffb8-0000-1000-8000-00805f9b34fb")
    val CCCD: UUID = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb")

    const val CMD_HEAT: Int = 0x05
    const val CMD_STATE: Int = 0x07
    const val CMD_MODE: Int = 0x08
    const val CMD_LEVEL: Int = 0x09

    fun buildCommand(cmd: Int, arg: Int, seq: Int): ByteArray =
        tfrockBuildCommand(cmd.toUByte(), arg.toUByte(), seq.toUByte())

    fun parseStatus(data: ByteArray): BleStatus? = tfrockParseStatus(data)
}
