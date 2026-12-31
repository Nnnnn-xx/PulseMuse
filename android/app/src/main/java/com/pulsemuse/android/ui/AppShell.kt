package com.pulsemuse.android.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Chat
import androidx.compose.material.icons.outlined.Lan
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.pulsemuse.android.AppState
import android.widget.Toast
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive

enum class AppTab(val label: String, val testTag: String) {
    CONTROL("控制", "tab-control"),
    AI("AI", "tab-ai"),
    SERVICE("接口", "tab-service"),
    SETTINGS("设置", "tab-settings"),
}

private fun AppTab.icon(): ImageVector = when (this) {
    AppTab.CONTROL -> Icons.Outlined.Tune
    AppTab.AI -> Icons.AutoMirrored.Outlined.Chat
    AppTab.SERVICE -> Icons.Outlined.Lan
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
        val context = LocalContext.current
        LaunchedEffect(selected) {
            if (selected == AppTab.SETTINGS) {
                while (isActive) {
                    state.device.refresh()
                    delay(300)
                }
            }
        }
        LaunchedEffect(state.device.disconnectNotice) {
            val notice = state.device.disconnectNotice
            if (notice != null) {
                Toast.makeText(context, notice, Toast.LENGTH_LONG).show()
                state.device.clearDisconnectNotice()
            }
        }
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
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(58.dp)
                                .padding(horizontal = 8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            AppTab.entries.forEach { tab ->
                                val active = selected == tab
                                Column(
                                    modifier = Modifier
                                        .weight(1f)
                                        .fillMaxHeight()
                                        .clip(RoundedCornerShape(18.dp))
                                        .clickable { selected = tab }
                                        .testTag(tab.testTag),
                                    verticalArrangement = Arrangement.Center,
                                    horizontalAlignment = Alignment.CenterHorizontally,
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .width(44.dp)
                                            .height(26.dp)
                                            .clip(RoundedCornerShape(13.dp))
                                            .background(if (active) colors.accentSoft else Color.Transparent),
                                        contentAlignment = Alignment.Center,
                                    ) {
                                        Icon(
                                            imageVector = tab.icon(),
                                            contentDescription = tab.label,
                                            tint = if (active) colors.accent else colors.muted,
                                            modifier = Modifier.size(20.dp),
                                        )
                                    }
                                    Spacer(modifier = Modifier.height(2.dp))
                                    Text(
                                        text = tab.label,
                                        style = MaterialTheme.typography.labelSmall,
                                        color = if (active) colors.accent else colors.muted,
                                    )
                                }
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
                    AppTab.SERVICE -> ServiceScreen(state)
                    AppTab.SETTINGS -> SettingsScreen(state)
                }
            }
        }
    }
}
