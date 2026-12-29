package com.pulsemuse.android

import com.pulsemuse.android.core.CoreBridge
import com.pulsemuse.core.AppTheme
import com.pulsemuse.core.CoreException

class FakeCoreBridge(initialTheme: AppTheme = AppTheme.SYSTEM) : CoreBridge {
    var savedTheme: AppTheme = initialTheme
    var configJson: String = "{}"
    var failSave: Boolean = false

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
}
