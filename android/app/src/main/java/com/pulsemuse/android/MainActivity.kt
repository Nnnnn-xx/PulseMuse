package com.pulsemuse.android

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import com.pulsemuse.android.ble.AndroidBleTransport
import com.pulsemuse.android.core.KeystoreSecureStorage
import com.pulsemuse.android.core.SecureStorage
import com.pulsemuse.android.core.UniffiCoreBridge
import com.pulsemuse.android.core.UniffiDeviceControlBridge
import com.pulsemuse.android.service.AndroidForegroundServiceHost
import com.pulsemuse.android.service.DeviceControlRuntime
import com.pulsemuse.android.sound.AndroidSoundCapture
import com.pulsemuse.android.ui.PulseMuseApp
import com.pulsemuse.android.ui.rememberBluetoothPermissionUi
import com.pulsemuse.android.ui.rememberSoundPermissionUi
import com.pulsemuse.core.AndroidControl
import com.pulsemuse.core.AndroidSecretStore
import com.pulsemuse.core.setSecretStore

class MainActivity : ComponentActivity() {
    private lateinit var state: AppState
    private lateinit var deviceController: DeviceController

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        System.loadLibrary("pulsemuse_core")
        TlsInitializer.init(applicationContext)
        val secureStorage = KeystoreSecureStorage(applicationContext)
        setSecretStore(object : AndroidSecretStore {
            override fun getSecret(dataDir: String, name: String): String? =
                secureStorage.readSecret(name)

            override fun setSecret(dataDir: String, name: String, value: String?) {
                secureStorage.writeSecret(name, value)
            }
        })
        val dataDir = filesDir.absolutePath
        val coreBridge = UniffiCoreBridge(dataDir)
        val transport = AndroidBleTransport(applicationContext)
        val host = AndroidForegroundServiceHost(applicationContext)
        val soundCapture = AndroidSoundCapture(applicationContext)
        val saved = coreBridge.readDeviceSelection()
        val control = AndroidControl(transport, host, soundCapture, saved.address, saved.name, saved.kind)
        coreBridge.attachControl(control)
        deviceController = DeviceController(
            bridge = UniffiDeviceControlBridge(control),
            scanner = transport,
            coreBridge = coreBridge,
            soundCapture = soundCapture,
        )
        DeviceControlRuntime.stopAction = { deviceController.stop() }
        DeviceControlRuntime.statusProvider = { deviceController.statusSummary() }
        state = AppState(coreBridge, deviceController, secureStorage)
        setContent {
            val permissions = rememberBluetoothPermissionUi()
            val soundPermissions = rememberSoundPermissionUi()
            PulseMuseApp(state, permissions, soundPermissions)
        }
    }

    override fun onDestroy() {
        if (isFinishing) {
            DeviceControlRuntime.stopAction = null
            DeviceControlRuntime.statusProvider = null
            deviceController.shutdown()
        }
        super.onDestroy()
    }
}
