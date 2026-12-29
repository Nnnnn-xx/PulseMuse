package com.pulsemuse.android

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import com.pulsemuse.android.core.UniffiCoreBridge
import com.pulsemuse.android.ui.PulseMuseApp

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val state = AppState(UniffiCoreBridge(filesDir.absolutePath))
        setContent {
            PulseMuseApp(state)
        }
    }
}
