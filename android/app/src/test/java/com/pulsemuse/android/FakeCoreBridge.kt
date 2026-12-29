package com.pulsemuse.android

import com.pulsemuse.android.core.CoreBridge
import com.pulsemuse.core.AppTheme
import com.pulsemuse.core.CoreException
import com.pulsemuse.core.SavedDevice

class FakeCoreBridge(initialTheme: AppTheme = AppTheme.SYSTEM) : CoreBridge {
    var savedTheme: AppTheme = initialTheme
    var configJson: String = "{}"
    var failSave: Boolean = false
    var savedDevice: SavedDevice = SavedDevice(null, "TF-ROCK")

    override fun coreVersion(): String = "0.1.0"
    override fun configPath(): String = "/data/user/0/com.pulsemuse.android/files/config.json"
    override fun loadConfigJson(): String = configJson
    override fun updateConfigJson(patchJson: String) {
        configJson = patchJson
    }
    override fun readTheme(): AppTheme = savedTheme
    override fun setTheme(theme: AppTheme) {
        if (failSave) throw CoreException.Io()
        savedTheme = theme
        configJson = """{"appearance":{"theme":"${theme.name.lowercase()}"}}"""
    }
    override fun readDeviceSelection(): SavedDevice = savedDevice
    override fun saveDeviceSelection(address: String?, name: String) {
        savedDevice = SavedDevice(address, name)
    }
}
