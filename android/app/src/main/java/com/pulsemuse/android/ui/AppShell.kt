package com.pulsemuse.android.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Chat
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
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
import androidx.compose.foundation.layout.WindowInsets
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
    PulseMuseTheme(state.theme, state.accent) {
        val colors = pulseColors
        var selected by rememberSaveable { mutableStateOf(AppTab.CONTROL) }
        Scaffold(
            containerColor = colors.bg,
            bottomBar = {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 22.dp, vertical = 6.dp),
                ) {
                    Surface(
                        modifier = Modifier.fillMaxWidth(),
                        shape = RoundedCornerShape(24.dp),
                        color = colors.surface,
                        border = BorderStroke(1.dp, colors.border),
                        shadowElevation = if (colors.dark) 0.dp else 6.dp,
                        tonalElevation = 0.dp,
                    ) {
                        NavigationBar(
                            modifier = Modifier.height(56.dp),
                            containerColor = colors.surface,
                            contentColor = colors.fg,
                            tonalElevation = 0.dp,
                            windowInsets = WindowInsets(0, 0, 0, 0),
                        ) {
                            AppTab.entries.forEach { tab ->
                                val active = selected == tab
                                NavigationBarItem(
                                    selected = active,
                                    onClick = { selected = tab },
                                    icon = {
                                        Icon(
                                            imageVector = tab.icon(),
                                            contentDescription = tab.label,
                                            modifier = Modifier.size(22.dp),
                                        )
                                    },
                                    label = {
                                        Text(
                                            tab.label,
                                            style = MaterialTheme.typography.labelSmall,
                                        )
                                    },
                                    alwaysShowLabel = true,
                                    modifier = Modifier.testTag(tab.testTag),
                                    colors = NavigationBarItemDefaults.colors(
                                        selectedIconColor = colors.accent,
                                        selectedTextColor = colors.accent,
                                        indicatorColor = colors.accentSoft,
                                        unselectedIconColor = colors.muted,
                                        unselectedTextColor = colors.muted,
                                    ),
                                )
                            }
                        }
                    }
                }
            },
        ) { padding ->
            Box(
                Modifier
                    .fillMaxSize()
                    .padding(padding),
            ) {
                when (selected) {
                    AppTab.CONTROL -> ControlScreen(
                        controller = state.device,
                        permissions = permissions,
                        soundPermissions = soundPermissions,
                        onStop = { state.stopDevice() },
                    )
                    AppTab.AI -> AiScreen(state)
                    AppTab.SETTINGS -> SettingsScreen(state)
                }
            }
        }
    }
}
