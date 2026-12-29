package com.pulsemuse.android

import com.pulsemuse.android.ble.BleProtocol
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class BleProtocolTest {
    @Test
    fun commandFramesMatchProtocolDoc() {
        assertArrayEquals(
            byteArrayOf(3, 0x02, 0x00, 0x03, 0x09, 0x1e, 0xd9.toByte()),
            BleProtocol.buildCommand(BleProtocol.CMD_LEVEL, 30, 3),
        )
        assertArrayEquals(
            byteArrayOf(0x0e, 0x02, 0x00, 0x03, 0x07, 0x00, 0xf9.toByte()),
            BleProtocol.buildCommand(BleProtocol.CMD_STATE, 0, 0x0e),
        )
    }

    @Test
    fun parsesStatusFrameAndRejectsBadChecksum() {
        val body = ByteArray(14)
        val fields = intArrayOf(0x00, 55, 0x05, 1, 0x07, 1, 0x08, 3)
        for (i in fields.indices) body[i] = fields[i].toByte()
        val sum = body.fold(0) { acc, b -> (acc + (b.toInt() and 0xFF)) and 0xFF }
        val frame = byteArrayOf(1, 0x03, 0x00, 0x0f) + body + byteArrayOf(((-sum) and 0xFF).toByte())

        val status = BleProtocol.parseStatus(frame)
        assertNotNull(status)
        assertEquals(55, status!!.battery?.toInt())
        assertEquals(1, status.state?.toInt())
        assertEquals(3, status.mode?.toInt())
        assertEquals(true, status.heating)

        val bad = frame.copyOf()
        bad[4] = 1
        assertNull(BleProtocol.parseStatus(bad))
        assertNull(BleProtocol.parseStatus(byteArrayOf(1, 0x03, 0x00)))
    }
}
