package com.pulsemuse.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.pulsemuse.android.AppState
import com.pulsemuse.core.AppTheme

data class SettingsGroup(val title: String, val summary: String)

val SETTINGS_GROUPS = listOf(
    SettingsGroup("通用", "界面主题与应用偏好"),
    SettingsGroup("模型配置", "供应商、模型列表与角色模型"),
    SettingsGroup("角色库", "人设卡、主角卡与世界书"),
    SettingsGroup("WebDAV 同步", "同步地址、同步密码与同步项"),
    SettingsGroup("控制规则", "共享控制规则与设备控制规则"),
    SettingsGroup("系统提示词", "调整 AI 文风与写作规则"),
    SettingsGroup("关于", "版本与应用私有目录"),
)

private val THEME_OPTIONS = listOf(
    AppTheme.LIGHT to "浅色",
    AppTheme.DARK to "深色",
    AppTheme.SYSTEM to "跟随系统",
)

@Composable
fun SettingsScreen(state: AppState) {
    LazyColumn(
        modifier = Modifier.fillMaxSize().padding(16.dp).testTag("screen-settings"),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Text("设置", style = MaterialTheme.typography.headlineMedium)
        }
        items(SETTINGS_GROUPS, key = { it.title }) { group ->
            SettingsGroupCard(group, state)
        }
    }
}

@Composable
private fun SettingsGroupCard(group: SettingsGroup, state: AppState) {
    Card(modifier = Modifier.fillMaxWidth().testTag("settings-group-${group.title}")) {
        Column(modifier = Modifier.padding(16.dp)) {
            Text(group.title, style = MaterialTheme.typography.titleMedium)
            Text(
                group.summary,
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.padding(top = 4.dp),
            )
            when (group.title) {
                "通用" -> ThemeSelector(state)
                "模型配置" -> ModelConfigSection(state.ai)
                "角色库" -> RoleLibrarySection(state.ai, Modifier.padding(top = 8.dp))
                "关于" -> AboutDetails(state)
            }
        }
    }
}

@Composable
private fun ThemeSelector(state: AppState) {
    Column(modifier = Modifier.padding(top = 12.dp)) {
        Text("界面主题", style = MaterialTheme.typography.labelLarge)
        Row(
            modifier = Modifier.padding(top = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            THEME_OPTIONS.forEach { (theme, label) ->
                FilterChip(
                    modifier = Modifier.testTag("theme-$label"),
                    selected = state.theme == theme,
                    onClick = { state.selectTheme(theme) },
                    label = { Text(label) },
                )
            }
        }
        state.themeError?.let { message ->
            Text(
                message,
                color = MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.padding(top = 4.dp),
            )
        }
    }
}

@Composable
private fun AboutDetails(state: AppState) {
    Column(modifier = Modifier.padding(top = 8.dp)) {
        Text("核心版本：${state.coreVersion}", style = MaterialTheme.typography.bodySmall)
        Text("配置路径：${state.configPath}", style = MaterialTheme.typography.bodySmall)
    }
}
