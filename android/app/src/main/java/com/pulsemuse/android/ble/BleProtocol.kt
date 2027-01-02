package com.pulsemuse.android.ble

import com.pulsemuse.core.BleStatus
import com.pulsemuse.core.afterkissBuildLevels
import com.pulsemuse.core.afterkissParseStatus
import com.pulsemuse.core.tfrockBuildCommand
import com.pulsemuse.core.tfrockParseStatus
import java.util.UUID

/** TF-ROCK / AfterKiss GATT UUIDs and command constants; frame codecs live in the Rust core. */
object BleProtocol {
    // TF-ROCK
    val CHAR_STATUS_READ: UUID = UUID.fromString("0000ffb4-0000-1000-8000-00805f9b34fb")
    val CHAR_COMMAND: UUID = UUID.fromString("0000ffb5-0000-1000-8000-00805f9b34fb")
    val CHAR_STREAM: UUID = UUID.fromString("0000ffb7-0000-1000-8000-00805f9b34fb")
    val CHAR_NOTIFY: UUID = UUID.fromString("0000ffb8-0000-1000-8000-00805f9b34fb")
    val CCCD: UUID = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb")

    const val CMD_HEAT: Int = 0x05
    const val CMD_STATE: Int = 0x07
    const val CMD_MODE: Int = 0x08
    const val CMD_LEVEL: Int = 0x09

    // AfterKiss
    val AFTER_CHAR_STATUS: UUID = UUID.fromString("00009001-0000-1000-8000-00805f9b34fb")
    val AFTER_CHAR_CONTROL: UUID = UUID.fromString("00009002-0000-1000-8000-00805f9b34fb")

    fun buildCommand(cmd: Int, arg: Int, seq: Int): ByteArray =
        tfrockBuildCommand(cmd.toUByte(), arg.toUByte(), seq.toUByte())

    fun parseStatus(data: ByteArray): BleStatus? = tfrockParseStatus(data)

    fun buildAfterKissLevels(stretch: Int, vibrationA: Int, vibrationB: Int): ByteArray =
        afterkissBuildLevels(
            stretch.coerceIn(0, 100).toUByte(),
            vibrationA.coerceIn(0, 100).toUByte(),
            vibrationB.coerceIn(0, 100).toUByte(),
        )

    fun parseAfterKissStatus(data: ByteArray): BleStatus? = afterkissParseStatus(data)
}
