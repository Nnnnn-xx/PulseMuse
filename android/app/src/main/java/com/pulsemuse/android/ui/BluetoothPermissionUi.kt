package com.pulsemuse.android.ui

import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothManager
import android.content.Context
import android.content.Intent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.pulsemuse.android.ble.BlePermissions

/** UI seam for Bluetooth permission/state; tests substitute a fake. */
interface BluetoothPermissionUi {
    val granted: Boolean
    val bluetoothEnabled: Boolean
    fun requestPermissions()
    fun enableBluetooth()
}

@Composable
fun rememberBluetoothPermissionUi(): BluetoothPermissionUi {
    val context = LocalContext.current
    var granted by remember { mutableStateOf(BlePermissions.hasBlePermissions(context)) }
    var bluetoothEnabled by remember { mutableStateOf(isBluetoothEnabled(context)) }

    val permissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions(),
    ) {
        granted = BlePermissions.hasBlePermissions(context)
    }
    val enableLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.StartActivityForResult(),
    ) {
        bluetoothEnabled = isBluetoothEnabled(context)
    }

    val lifecycleOwner = LocalLifecycleOwner.current
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                granted = BlePermissions.hasBlePermissions(context)
                bluetoothEnabled = isBluetoothEnabled(context)
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    return remember(granted, bluetoothEnabled, permissionLauncher, enableLauncher) {
        object : BluetoothPermissionUi {
            override val granted: Boolean = granted
            override val bluetoothEnabled: Boolean = bluetoothEnabled
            override fun requestPermissions() {
                permissionLauncher.launch(BlePermissions.requiredPermissions().toTypedArray())
            }

            override fun enableBluetooth() {
                enableLauncher.launch(Intent(BluetoothAdapter.ACTION_REQUEST_ENABLE))
            }
        }
    }
}

private fun isBluetoothEnabled(context: Context): Boolean {
    val manager = context.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager
    return manager?.adapter?.isEnabled == true
}
