package com.pulsemuse.android.ble

import com.pulsemuse.core.BleStatus
import java.util.UUID

/** TF-ROCK GATT UUIDs and 7-byte command/status frame codec (see docs/PROTOCOL.md). */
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

    /** 7-byte frame: seq, type=0x02, len=3, cmd, arg, checksum=-(cmd+arg). */
    fun buildCommand(cmd: Int, arg: Int, seq: Int): ByteArray {
        val c = cmd and 0xFF
        val a = arg and 0xFF
        val checksum = (-(c + a)) and 0xFF
        return byteArrayOf(
            (seq and 0xFF).toByte(),
            0x02,
            0x00,
            0x03,
            c.toByte(),
            a.toByte(),
            checksum.toByte(),
        )
    }

    /** Parse a 19-byte status frame (type 0x01 / 0x03) from the 0xFFB8 notification. */
    fun parseStatus(data: ByteArray): BleStatus? {
        if (data.size < 5) return null
        val type = data[1].toInt() and 0xFF
        val length = ((data[2].toInt() and 0xFF) shl 8) or (data[3].toInt() and 0xFF)
        if ((type != 0x01 && type != 0x03) || length != 15 || data.size < 4 + length) return null
        val payload = data.copyOfRange(4, 4 + length)
        val body = payload.copyOfRange(0, 14)
        val checksum = payload[14].toInt() and 0xFF
        val sum = body.fold(0) { acc, byte -> (acc + (byte.toInt() and 0xFF)) and 0xFF }
        if (checksum != ((-sum) and 0xFF)) return null
        fun field(id: Int): Int? {
            for (i in 0 until 7) {
                if ((body[i * 2].toInt() and 0xFF) == id) {
                    return body[i * 2 + 1].toInt() and 0xFF
                }
            }
            return null
        }
        return BleStatus(
            battery = field(0x00)?.toUByte(),
            state = field(0x07)?.toUByte(),
            mode = field(0x08)?.toUByte(),
            heating = field(0x05)?.let { it != 0 },
        )
    }
}
