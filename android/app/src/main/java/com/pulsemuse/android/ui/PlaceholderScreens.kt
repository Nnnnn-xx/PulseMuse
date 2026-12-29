package com.pulsemuse.android.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp

@Composable
fun ControlScreen() {
    Column(
        modifier = Modifier.fillMaxSize().padding(24.dp).testTag("screen-control"),
    ) {
        Text("控制", style = MaterialTheme.typography.headlineMedium)
        Text(
            "设备连接、强度、预设模式、波形与声音共鸣将在后续步骤接入。",
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier.padding(top = 12.dp),
        )
    }
}

@Composable
fun AiScreen() {
    Column(
        modifier = Modifier.fillMaxSize().padding(24.dp).testTag("screen-ai"),
    ) {
        Text("AI", style = MaterialTheme.typography.headlineMedium)
        Text(
            "会话、角色库与设备状态栏将在后续步骤接入。",
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier.padding(top = 12.dp),
        )
    }
}
