package com.pulsemuse.android.ui

import android.widget.Toast
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Chat
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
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

@OptIn(ExperimentalFoundationApi::class)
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
                val context = LocalContext.current
                Surface(
                    modifier = Modifier.fillMaxWidth().height(52.dp),
                    color = MaterialTheme.colorScheme.surface,
                    tonalElevation = 3.dp,
                ) {
                    Row(
                        modifier = Modifier.fillMaxSize(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceEvenly,
                    ) {
                        AppTab.entries.forEach { tab ->
                            val active = selected == tab
                            Box(
                                modifier = Modifier
                                    .weight(1f)
                                    .fillMaxHeight()
                                    .combinedClickable(
                                        onClick = { selected = tab },
                                        onLongClick = {
                                            Toast.makeText(context, tab.label, Toast.LENGTH_SHORT).show()
                                        },
                                    )
                                    .testTag(tab.testTag),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(
                                    imageVector = tab.icon(),
                                    contentDescription = tab.label,
                                    tint = if (active) {
                                        MaterialTheme.colorScheme.primary
                                    } else {
                                        MaterialTheme.colorScheme.onSurfaceVariant
                                    },
                                )
                            }
                        }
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
