package com.pulsemuse.android

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import com.pulsemuse.android.core.KeystoreSecureStorage
import com.pulsemuse.android.core.UniffiCoreBridge
import com.pulsemuse.android.ui.PulseMuseApp

class MainActivity : ComponentActivity() {
    private lateinit var state: AppState

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        state = AppState(
            UniffiCoreBridge(filesDir.absolutePath),
            KeystoreSecureStorage(this),
        )
        state.onAppStart()
        setContent {
            PulseMuseApp(state)
        }
    }

    override fun onDestroy() {
        state.onAppExit()
        super.onDestroy()
    }
}
