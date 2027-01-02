package com.pulsemuse.android.ble

import android.annotation.SuppressLint
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothGatt
import android.bluetooth.BluetoothGattCallback
import android.bluetooth.BluetoothGattCharacteristic
import android.bluetooth.BluetoothGattDescriptor
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothProfile
import android.bluetooth.le.ScanCallback
import android.bluetooth.le.ScanResult
import android.bluetooth.le.ScanSettings
import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import com.pulsemuse.core.BleDevice
import com.pulsemuse.core.BleException
import com.pulsemuse.core.BleStatus
import com.pulsemuse.core.BleTransport
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import kotlin.math.roundToInt

/** Kotlin-side scan seam used by the control screen; tests substitute a fake. */
interface BleScanner {
    fun scanDevices(timeoutSecs: Long): List<BleDevice>
}

/**
 * Android BLE implementation of the Rust core's [BleTransport] foreign trait.
 *
 * The Rust control worker calls these methods from its own thread; GATT
 * callbacks are delivered on the main looper and wake the waiting worker.
 */
@SuppressLint("MissingPermission")
class AndroidBleTransport(private val context: Context) : BleTransport, BleScanner {
    private val handler = Handler(Looper.getMainLooper())
    private val adapter: BluetoothAdapter?
        get() = (context.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager)?.adapter

    private val lock = Any()
    private val scanLock = Any()
    private var gatt: BluetoothGatt? = null
    private var connecting = false
    private var statusChar: BluetoothGattCharacteristic? = null
    private var cmdChar: BluetoothGattCharacteristic? = null
    private var streamChar: BluetoothGattCharacteristic? = null
    private var notifyChar: BluetoothGattCharacteristic? = null
    private var afterStatusChar: BluetoothGattCharacteristic? = null
    private var afterControlChar: BluetoothGattCharacteristic? = null
    @Volatile
    private var deviceKind: String = "tfrock"

    private val notifications = ConcurrentLinkedQueue<BleStatus>()
    private val seq = AtomicInteger(0)

    @Volatile
    private var connected = false

    private var connectLatch: CountDownLatch? = null
    private var discoverLatch: CountDownLatch? = null
    private var discoverOk = false
    private var opLatch: CountDownLatch? = null
    private var opOk = false
    private var opValue: ByteArray? = null

    private fun isCurrent(gatt: BluetoothGatt): Boolean = synchronized(lock) {
        when {
            this.gatt === gatt -> true
            connecting && this.gatt == null -> {
                // connectGatt 返回前回调可能已经到达，先认领该连接。
                this.gatt = gatt
                true
            }
            else -> false
        }
    }

    private val gattCallback = object : BluetoothGattCallback() {
        override fun onConnectionStateChange(gatt: BluetoothGatt, status: Int, newState: Int) {
            if (!isCurrent(gatt)) return
            if (newState == BluetoothProfile.STATE_CONNECTED && status == BluetoothGatt.GATT_SUCCESS) {
                connected = true
                connectLatch?.countDown()
            } else if (newState == BluetoothProfile.STATE_DISCONNECTED || status != BluetoothGatt.GATT_SUCCESS) {
                connected = false
                connectLatch?.countDown()
                discoverLatch?.countDown()
                opLatch?.countDown()
            }
        }

        override fun onServicesDiscovered(gatt: BluetoothGatt, status: Int) {
            if (!isCurrent(gatt)) return
            discoverOk = status == BluetoothGatt.GATT_SUCCESS
            discoverLatch?.countDown()
        }

        override fun onCharacteristicRead(
            gatt: BluetoothGatt,
            characteristic: BluetoothGattCharacteristic,
            value: ByteArray,
            status: Int,
        ) {
            if (!isCurrent(gatt)) return
            opValue = value
            opOk = status == BluetoothGatt.GATT_SUCCESS
            opLatch?.countDown()
        }

        @Deprecated("Deprecated in Java")
        override fun onCharacteristicRead(
            gatt: BluetoothGatt,
            characteristic: BluetoothGattCharacteristic,
            status: Int,
        ) {
            if (!isCurrent(gatt)) return
            @Suppress("DEPRECATION")
            opValue = characteristic.value
            opOk = status == BluetoothGatt.GATT_SUCCESS
            opLatch?.countDown()
        }

        override fun onCharacteristicWrite(
            gatt: BluetoothGatt,
            characteristic: BluetoothGattCharacteristic,
            status: Int,
        ) {
            if (!isCurrent(gatt)) return
            opOk = status == BluetoothGatt.GATT_SUCCESS
            opLatch?.countDown()
        }

        override fun onDescriptorWrite(
            gatt: BluetoothGatt,
            descriptor: BluetoothGattDescriptor,
            status: Int,
        ) {
            if (!isCurrent(gatt)) return
            opOk = status == BluetoothGatt.GATT_SUCCESS
            opLatch?.countDown()
        }

        override fun onCharacteristicChanged(
            gatt: BluetoothGatt,
            characteristic: BluetoothGattCharacteristic,
            value: ByteArray,
        ) {
            if (!isCurrent(gatt)) return
            handleNotification(characteristic.uuid, value)
        }

        @Deprecated("Deprecated in Java")
        override fun onCharacteristicChanged(
            gatt: BluetoothGatt,
            characteristic: BluetoothGattCharacteristic,
        ) {
            if (!isCurrent(gatt)) return
            @Suppress("DEPRECATION")
            handleNotification(characteristic.uuid, characteristic.value)
        }
    }

    private fun handleNotification(uuid: java.util.UUID, value: ByteArray) {
        when (uuid) {
            BleProtocol.CHAR_NOTIFY -> BleProtocol.parseStatus(value)?.let { notifications.add(it) }
            BleProtocol.AFTER_CHAR_STATUS ->
                BleProtocol.parseAfterKissStatus(value)?.let { notifications.add(it) }
        }
    }

    private fun scanForResults(
        adapter: BluetoothAdapter,
        timeoutSecs: Long,
        onResult: (ScanResult) -> Boolean,
    ) {
        val scanner = adapter.bluetoothLeScanner ?: throw BleException.BluetoothUnavailable()
        val done = CountDownLatch(1)
        val callback = object : ScanCallback() {
            override fun onScanResult(callbackType: Int, result: ScanResult) {
                if (onResult(result)) done.countDown()
            }

            override fun onScanFailed(errorCode: Int) {
                done.countDown()
            }
        }
        try {
            scanner.startScan(
                null,
                ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build(),
                callback,
            )
            done.await(timeoutSecs.coerceAtLeast(1), TimeUnit.SECONDS)
        } catch (e: SecurityException) {
            throw BleException.PermissionDenied()
        } finally {
            runCatching { scanner.stopScan(callback) }
        }
    }

    override fun scanDevices(timeoutSecs: Long): List<BleDevice> = synchronized(scanLock) {
        val adapter = requireAdapter()
        val found = ConcurrentHashMap<String, BleDevice>()
        scanForResults(adapter, timeoutSecs) { result ->
            val device = result.device ?: return@scanForResults false
            val name = result.scanRecord?.deviceName?.takeIf { it.isNotBlank() }
                ?: device.name?.takeIf { it.isNotBlank() }
                ?: return@scanForResults false
            val address = device.address
            val rssi = result.rssi.toShort()
            val existing = found[address]
            if (existing == null || (existing.rssi ?: Short.MIN_VALUE) < rssi) {
                found[address] = BleDevice(address, name, rssi)
            }
            false
        }
        found.values.sortedByDescending { it.rssi ?: Short.MIN_VALUE }
    }

    override fun connect(kind: String, address: String?, name: String, timeoutSecs: ULong): BleStatus? {
        val adapter = requireAdapter()
        val timeout = timeoutSecs.toLong().coerceAtLeast(1)
        val targetKind = kind.lowercase()
        val device = scanForDevice(adapter, address, name, timeout) ?: throw BleException.NotFound()
        disconnect()

        val latch = CountDownLatch(1)
        connectLatch = latch
        synchronized(lock) { connecting = true }
        val newGatt = try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
                device.connectGatt(
                    context,
                    false,
                    gattCallback,
                    BluetoothDevice.TRANSPORT_LE,
                    BluetoothDevice.PHY_LE_1M_MASK,
                    handler,
                )
            } else {
                device.connectGatt(context, false, gattCallback, BluetoothDevice.TRANSPORT_LE)
            }
        } catch (e: SecurityException) {
            synchronized(lock) { connecting = false }
            throw BleException.PermissionDenied()
        } ?: run {
            synchronized(lock) { connecting = false }
            throw BleException.ConnectFailed("无法创建 GATT 连接")
        }
        synchronized(lock) {
            if (gatt == null) gatt = newGatt
            connecting = false
        }

        if (!latch.await(timeout, TimeUnit.SECONDS)) {
            disconnect()
            throw BleException.ConnectFailed("连接超时")
        }
        if (!connected) {
            disconnect()
            throw BleException.ConnectFailed("设备未连接")
        }

        val discover = CountDownLatch(1)
        discoverLatch = discover
        discoverOk = false
        if (!newGatt.discoverServices()) {
            disconnect()
            throw BleException.GattFailed("无法发现 GATT 服务")
        }
        if (!discover.await(timeout, TimeUnit.SECONDS) || !discoverOk) {
            disconnect()
            throw BleException.GattFailed("发现 GATT 服务失败")
        }

        val chars = newGatt.services.flatMap { it.characteristics }
        fun find(uuid: java.util.UUID): BluetoothGattCharacteristic? =
            chars.firstOrNull { it.uuid == uuid }

        if (targetKind == "afterkiss") {
            val status = find(BleProtocol.AFTER_CHAR_STATUS)
            val control = find(BleProtocol.AFTER_CHAR_CONTROL)
            if (status == null || control == null) {
                disconnect()
                throw BleException.GattFailed("设备缺少 AfterKiss 特征")
            }
            deviceKind = "afterkiss"
            afterStatusChar = status
            afterControlChar = control
            if (!enableNotifications(newGatt, status)) {
                disconnect()
                throw BleException.GattFailed("订阅 AfterKiss 通知失败")
            }
            return null
        }

        val status = find(BleProtocol.CHAR_STATUS_READ)
        val command = find(BleProtocol.CHAR_COMMAND)
        val stream = find(BleProtocol.CHAR_STREAM)
        val notify = find(BleProtocol.CHAR_NOTIFY)
        if (status == null || command == null || stream == null || notify == null) {
            disconnect()
            throw BleException.GattFailed("设备缺少 TF-ROCK 特征")
        }
        deviceKind = "tfrock"
        statusChar = status
        cmdChar = command
        streamChar = stream
        notifyChar = notify

        if (!enableNotifications(newGatt, notify)) {
            disconnect()
            throw BleException.GattFailed("订阅状态通知失败")
        }
        return readStatus(newGatt, status)
    }

    override fun setLevels(stretch: UByte, vibrationA: UByte, vibrationB: UByte, fast: Boolean) {
        if (deviceKind == "afterkiss") {
            writeAfterKissLevels(stretch.toInt(), vibrationA.toInt(), vibrationB.toInt())
            return
        }
        val level = ((vibrationA.toInt() * 50.0) / 100.0).roundToInt().coerceIn(0, 50)
        writeFrame(BleProtocol.CMD_LEVEL, level, fast)
    }

    override fun vibrate(level: UByte, fast: Boolean) {
        if (deviceKind == "afterkiss") {
            val pct = (level.toInt() * 2).coerceIn(0, 100)
            writeAfterKissLevels(pct, pct, pct)
            return
        }
        writeFrame(BleProtocol.CMD_LEVEL, level.toInt(), fast)
    }

    override fun setMode(mode: UByte) {
        if (deviceKind == "afterkiss") throw BleException.GattFailed("AfterKiss 不支持预设模式")
        writeFrame(BleProtocol.CMD_MODE, mode.toInt(), false)
    }

    override fun heat(on: Boolean) {
        if (deviceKind == "afterkiss") throw BleException.GattFailed("AfterKiss 不支持加热")
        writeFrame(BleProtocol.CMD_HEAT, if (on) 1 else 0, false)
    }

    override fun stop() {
        if (deviceKind == "afterkiss") {
            writeAfterKissLevels(0, 0, 0)
            return
        }
        val fast = runCatching { writeFrame(BleProtocol.CMD_STATE, 0, true) }
        val slow = runCatching { writeFrame(BleProtocol.CMD_STATE, 0, false) }
        if (fast.isSuccess || slow.isSuccess) return
        throw (slow.exceptionOrNull() as? BleException)
            ?: (fast.exceptionOrNull() as? BleException)
            ?: BleException.GattFailed("停止失败")
    }

    override fun isConnected(): Boolean = connected && synchronized(lock) { gatt != null }

    override fun disconnect() {
        val current = synchronized(lock) {
            val value = gatt
            gatt = null
            connecting = false
            value
        }
        connected = false
        statusChar = null
        cmdChar = null
        streamChar = null
        notifyChar = null
        afterStatusChar = null
        afterControlChar = null
        connectLatch?.countDown()
        discoverLatch?.countDown()
        opLatch?.countDown()
        if (current != null) {
            runCatching { current.disconnect() }
            runCatching { current.close() }
        }
    }

    override fun drainStatuses(): List<BleStatus> {
        val out = mutableListOf<BleStatus>()
        while (true) {
            out += notifications.poll() ?: break
        }
        return out
    }

    private fun requireAdapter(): BluetoothAdapter {
        val adapter = adapter ?: throw BleException.BluetoothUnavailable()
        if (!adapter.isEnabled) throw BleException.BluetoothUnavailable()
        return adapter
    }

    private fun scanForDevice(
        adapter: BluetoothAdapter,
        address: String?,
        name: String,
        timeoutSecs: Long,
    ): BluetoothDevice? = synchronized(scanLock) {
        val found = java.util.concurrent.atomic.AtomicReference<BluetoothDevice?>()
        val bestRssi = java.util.concurrent.atomic.AtomicInteger(Int.MIN_VALUE)
        scanForResults(adapter, timeoutSecs) { result ->
            val device = result.device ?: return@scanForResults false
            val candidateName = result.scanRecord?.deviceName?.takeIf { it.isNotBlank() }
                ?: runCatching { device.name }.getOrNull()?.takeIf { it.isNotBlank() }
            val matches = if (!address.isNullOrBlank()) {
                device.address.equals(address, ignoreCase = true)
            } else {
                candidateName?.equals(name, ignoreCase = true) == true
            }
            if (matches && result.rssi > bestRssi.get()) {
                bestRssi.set(result.rssi)
                found.set(device)
                true
            } else {
                false
            }
        }
        found.get()
    }

    private enum class GattOpOutcome { NotStarted, Timeout, Rejected, Ok }

    private fun runGattOp(timeoutSecs: Long, start: () -> Boolean): GattOpOutcome {
        val latch = CountDownLatch(1)
        synchronized(lock) {
            opLatch = latch
            opOk = false
            opValue = null
        }
        val started = try {
            start()
        } catch (e: SecurityException) {
            throw BleException.PermissionDenied()
        }
        if (!started) return GattOpOutcome.NotStarted
        if (!latch.await(timeoutSecs, TimeUnit.SECONDS)) return GattOpOutcome.Timeout
        return if (opOk) GattOpOutcome.Ok else GattOpOutcome.Rejected
    }

    private fun enableNotifications(gatt: BluetoothGatt, characteristic: BluetoothGattCharacteristic): Boolean {
        if (!gatt.setCharacteristicNotification(characteristic, true)) return false
        val descriptor = characteristic.getDescriptor(BleProtocol.CCCD) ?: return false
        val outcome = runGattOp(3) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                gatt.writeDescriptor(descriptor, byteArrayOf(0x01, 0x00)) == BluetoothGatt.GATT_SUCCESS
            } else {
                @Suppress("DEPRECATION")
                descriptor.value = byteArrayOf(0x01, 0x00)
                @Suppress("DEPRECATION")
                gatt.writeDescriptor(descriptor)
            }
        }
        return outcome == GattOpOutcome.Ok
    }

    private fun readStatus(gatt: BluetoothGatt, characteristic: BluetoothGattCharacteristic): BleStatus? {
        val outcome = runGattOp(3) { gatt.readCharacteristic(characteristic) }
        if (outcome != GattOpOutcome.Ok) return null
        return opValue?.let { BleProtocol.parseStatus(it) }
    }

    private fun writeAfterKissLevels(stretch: Int, vibrationA: Int, vibrationB: Int) {
        val current = synchronized(lock) { gatt } ?: throw BleException.GattFailed("设备未连接")
        val characteristic = afterControlChar ?: throw BleException.GattFailed("设备未连接")
        val frame = BleProtocol.buildAfterKissLevels(stretch, vibrationA, vibrationB)
        val outcome = runGattOp(3) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                current.writeCharacteristic(
                    characteristic,
                    frame,
                    BluetoothGattCharacteristic.WRITE_TYPE_NO_RESPONSE,
                ) == BluetoothGatt.GATT_SUCCESS
            } else {
                @Suppress("DEPRECATION")
                characteristic.writeType = BluetoothGattCharacteristic.WRITE_TYPE_NO_RESPONSE
                @Suppress("DEPRECATION")
                characteristic.value = frame
                @Suppress("DEPRECATION")
                current.writeCharacteristic(characteristic)
            }
        }
        when (outcome) {
            GattOpOutcome.Ok -> return
            GattOpOutcome.NotStarted -> throw BleException.GattFailed("写入控制失败")
            GattOpOutcome.Timeout -> throw BleException.GattFailed("写入控制超时")
            GattOpOutcome.Rejected -> throw BleException.GattFailed("写入控制被拒绝")
        }
    }

    private fun writeFrame(cmd: Int, arg: Int, fast: Boolean) {
        val current = synchronized(lock) { gatt } ?: throw BleException.GattFailed("设备未连接")
        val characteristic = (if (fast) streamChar else cmdChar)
            ?: throw BleException.GattFailed("设备未连接")
        val frame = BleProtocol.buildCommand(cmd, arg, seq.incrementAndGet())
        val outcome = runGattOp(3) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                val writeType = if (fast) {
                    BluetoothGattCharacteristic.WRITE_TYPE_NO_RESPONSE
                } else {
                    BluetoothGattCharacteristic.WRITE_TYPE_DEFAULT
                }
                current.writeCharacteristic(characteristic, frame, writeType) == BluetoothGatt.GATT_SUCCESS
            } else {
                @Suppress("DEPRECATION")
                characteristic.writeType = if (fast) {
                    BluetoothGattCharacteristic.WRITE_TYPE_NO_RESPONSE
                } else {
                    BluetoothGattCharacteristic.WRITE_TYPE_DEFAULT
                }
                @Suppress("DEPRECATION")
                characteristic.value = frame
                @Suppress("DEPRECATION")
                current.writeCharacteristic(characteristic)
            }
        }
        when (outcome) {
            GattOpOutcome.Ok -> return
            GattOpOutcome.NotStarted -> throw BleException.GattFailed("写入命令失败")
            GattOpOutcome.Timeout -> throw BleException.GattFailed("写入命令超时")
            GattOpOutcome.Rejected -> throw BleException.GattFailed("写入命令被拒绝")
        }
    }
}
