package com.pulsemuse.android.core

import com.pulsemuse.core.AppTheme
import com.pulsemuse.core.SavedDevice
import com.pulsemuse.core.configPath as ffiConfigPath
import com.pulsemuse.core.coreVersion as ffiCoreVersion
import com.pulsemuse.core.loadConfigJson as ffiLoadConfigJson
import com.pulsemuse.core.readDeviceSelection as ffiReadDeviceSelection
import com.pulsemuse.core.readTheme as ffiReadTheme
import com.pulsemuse.core.saveDeviceSelection as ffiSaveDeviceSelection
import com.pulsemuse.core.setTheme as ffiSetTheme
import com.pulsemuse.core.updateConfigJson as ffiUpdateConfigJson

/** Kotlin seam over the Rust core; tests substitute a fake implementation. */
interface CoreBridge {
    fun coreVersion(): String
    fun configPath(): String
    fun loadConfigJson(): String
    fun updateConfigJson(patchJson: String)
    fun readTheme(): AppTheme
    fun setTheme(theme: AppTheme)
    fun readDeviceSelection(): SavedDevice
    fun saveDeviceSelection(address: String?, name: String)
}

/** Production bridge backed by the UniFFI-generated `pulsemuse_core` bindings. */
class UniffiCoreBridge(private val dataDir: String) : CoreBridge {
    override fun coreVersion(): String = ffiCoreVersion()

    override fun configPath(): String = ffiConfigPath(dataDir)

    override fun loadConfigJson(): String = ffiLoadConfigJson(dataDir)

    override fun updateConfigJson(patchJson: String) = ffiUpdateConfigJson(dataDir, patchJson)

    override fun readTheme(): AppTheme = ffiReadTheme(dataDir)

    override fun setTheme(theme: AppTheme) = ffiSetTheme(dataDir, theme)

    override fun readDeviceSelection(): SavedDevice = ffiReadDeviceSelection(dataDir)

    override fun saveDeviceSelection(address: String?, name: String) =
        ffiSaveDeviceSelection(dataDir, address, name)
}
