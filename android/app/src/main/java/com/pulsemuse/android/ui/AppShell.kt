package com.pulsemuse.android.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Chat
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.pulsemuse.android.AppState

enum class AppTab(val label: String, val testTag: String) {
    CONTROL("控制", "tab-control"),
    AI("AI", "tab-ai"),
    SETTINGS("设置", "tab-settings"),
}

private fun AppTab.icon(): ImageVector = when (this) {
    AppTab.CONTROL -> Icons.Outlined.Tune
    AppTab.AI -> Icons.AutoMirrored.Outlined.Chat
    AppTab.SETTINGS -> Icons.Outlined.Settings
}

@Composable
fun PulseMuseApp(
    state: AppState,
    permissions: BluetoothPermissionUi,
    soundPermissions: SoundPermissionUi,
) {
    PulseMuseTheme(state.theme) {
        var selected by rememberSaveable { mutableStateOf(AppTab.CONTROL) }
        Scaffold(
            bottomBar = {
                NavigationBar(modifier = Modifier.height(56.dp)) {
                    AppTab.entries.forEach { tab ->
                        NavigationBarItem(
                            modifier = Modifier.testTag(tab.testTag),
                            selected = selected == tab,
                            onClick = { selected = tab },
                            icon = { Icon(tab.icon(), contentDescription = null) },
                            label = { Text(tab.label) },
                        )
                    }
                }
            },
        ) { padding ->
            Box(Modifier.fillMaxSize().padding(padding)) {
                when (selected) {
                    AppTab.CONTROL -> ControlScreen(state.device, permissions, soundPermissions)
                    AppTab.AI -> AiScreen(state)
                    AppTab.SETTINGS -> SettingsScreen(state)
                }
            }
        }
    }
}
