package com.pulsemuse.android

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.pulsemuse.android.core.CoreBridge
import com.pulsemuse.core.AppTheme
import com.pulsemuse.core.CoreException

/** Shell state loaded from the Rust core on startup and persisted back on change. */
class AppState(
    private val bridge: CoreBridge,
    val device: DeviceController,
) {
    var theme: AppTheme by mutableStateOf(bridge.readTheme())
        private set

    var themeError: String? by mutableStateOf(null)
        private set

    val coreVersion: String = bridge.coreVersion()

    val configPath: String = bridge.configPath()

    val ai: AiState = AiState(bridge)

    fun selectTheme(next: AppTheme) {
        try {
            bridge.setTheme(next)
            theme = next
            themeError = null
        } catch (_: CoreException) {
            themeError = "保存主题失败"
        }
    }
}
