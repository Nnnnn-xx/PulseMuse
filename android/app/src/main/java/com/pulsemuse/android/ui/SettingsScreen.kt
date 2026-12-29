package com.pulsemuse.android.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ExpandLess
import androidx.compose.material.icons.outlined.ExpandMore
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.pulsemuse.android.AppState
import com.pulsemuse.core.AppTheme

enum class SettingsGroupKey {
    GENERAL,
    MODEL,
    DIALOG_MEMORY,
    WEBDAV,
    ABOUT,
}

data class SettingsGroup(
    val key: SettingsGroupKey,
    val title: String,
    val summary: String,
)

val SETTINGS_GROUPS = listOf(
    SettingsGroup(SettingsGroupKey.GENERAL, "通用", "界面主题与应用偏好"),
    SettingsGroup(SettingsGroupKey.MODEL, "模型与角色", "供应商、模型列表与角色分配"),
    SettingsGroup(SettingsGroupKey.DIALOG_MEMORY, "对话与记忆", "上下文与记忆、系统提示词、控制规则"),
    SettingsGroup(SettingsGroupKey.WEBDAV, "同步", "WebDAV 地址、同步密码与同步项"),
    SettingsGroup(SettingsGroupKey.ABOUT, "关于", "版本与应用私有目录"),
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
    var expanded by remember { mutableStateOf(false) }
    Card(modifier = Modifier.fillMaxWidth().testTag("settings-group-${group.title}")) {
        Column(modifier = Modifier.padding(16.dp)) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .clickable { expanded = !expanded }
                    .testTag("settings-group-toggle-${group.title}"),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(group.title, style = MaterialTheme.typography.titleMedium)
                    Text(
                        group.summary,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(top = 4.dp),
                    )
                }
                Icon(
                    if (expanded) Icons.Outlined.ExpandLess else Icons.Outlined.ExpandMore,
                    contentDescription = if (expanded) "收起" else "展开",
                    tint = MaterialTheme.colorScheme.primary,
                )
            }
            if (expanded) {
                HorizontalDivider(modifier = Modifier.padding(top = 8.dp))
                when (group.key) {
                    SettingsGroupKey.GENERAL -> ThemeSelector(state)
                    SettingsGroupKey.MODEL -> ModelConfigSection(state.ai)
                    SettingsGroupKey.DIALOG_MEMORY -> {
                        SettingsSubsection("上下文与记忆") {
                            MemorySettingsSection(state.ai, state.ai.snapshot)
                        }
                        SettingsSubsection("系统提示词") {
                            SystemPromptSettings(state)
                        }
                        SettingsSubsection("控制规则") {
                            SkillSettings(state)
                        }
                    }
                    SettingsGroupKey.WEBDAV -> WebDavSettings(state)
                    SettingsGroupKey.ABOUT -> AboutDetails(state)
                }
            }
        }
    }
}

@Composable
private fun SettingsSubsection(title: String, content: @Composable () -> Unit) {
    Surface(
        modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
        shape = RoundedCornerShape(12.dp),
        color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.3f),
        border = BorderStroke(
            1.dp,
            MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f),
        ),
    ) {
        Column(modifier = Modifier.padding(12.dp)) {
            Text(title, style = MaterialTheme.typography.titleSmall)
            Column(modifier = Modifier.padding(top = 4.dp)) {
                content()
            }
        }
    }
}

@Composable
private fun ThemeSelector(state: AppState) {
    Column(modifier = Modifier.padding(top = 12.dp)) {
        Text("界面主题", style = MaterialTheme.typography.labelLarge)
        Text(
            "选择后立即生效。",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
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
private fun WebDavSettings(state: AppState) {
    var url by remember(state.syncSettings) { mutableStateOf(state.syncSettings.url) }
    var username by remember(state.syncSettings) { mutableStateOf(state.syncSettings.username) }
    var appPassword by remember(state.syncSettings) { mutableStateOf(state.syncSettings.appPassword) }
    var syncPassword by remember(state.syncPassword) { mutableStateOf(state.syncPassword) }
    var items by remember(state.syncSettings.items) { mutableStateOf(state.syncSettings.items) }

    Column(
        modifier = Modifier.padding(top = 12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            "会在 WebDAV 地址下创建 PulseMuse 文件夹，所有同步文件都放在里面。",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        OutlinedTextField(
            value = url,
            onValueChange = { url = it },
            label = { Text("WebDAV URL") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("webdav-url"),
        )
        OutlinedTextField(
            value = username,
            onValueChange = { username = it },
            label = { Text("用户名") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("webdav-username"),
        )
        OutlinedTextField(
            value = appPassword,
            onValueChange = { appPassword = it },
            label = { Text("应用密码") },
            singleLine = true,
            visualTransformation = PasswordVisualTransformation(),
            modifier = Modifier.fillMaxWidth().testTag("webdav-app-password"),
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(
                onClick = { state.saveSyncSettings(url, username, appPassword, items) },
                modifier = Modifier.testTag("webdav-save"),
            ) { Text("保存配置") }
            Button(
                onClick = { state.testConnection(url, username, appPassword) },
                modifier = Modifier.testTag("webdav-test"),
            ) { Text("测试连接") }
        }
        state.connectionStatus?.let {
            Text(it, modifier = Modifier.testTag("webdav-connection-status"))
        }
        state.connectionError?.let {
            Text(
                it,
                color = MaterialTheme.colorScheme.error,
                modifier = Modifier.testTag("webdav-connection-error"),
            )
        }
        OutlinedTextField(
            value = syncPassword,
            onValueChange = { syncPassword = it },
            label = { Text("同步密码") },
            singleLine = true,
            visualTransformation = PasswordVisualTransformation(),
            modifier = Modifier.fillMaxWidth().testTag("sync-password"),
        )
        Button(
            onClick = { state.saveSyncPassword(syncPassword) },
            modifier = Modifier.testTag("sync-password-save"),
        ) { Text("保存同步密码") }

        Text("同步项", style = MaterialTheme.typography.labelLarge)
        Text(
            "同步项和 WebDAV 连接信息需点击“保存配置”后生效；同步、上传、下载都会使用当前填写内容，不会自动同步。",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        SyncItemRow(
            label = "Skill（共享控制规则 + 设备控制规则）",
            checked = items.skill,
            testTag = "sync-item-skill",
        ) { items = items.copy(skill = it) }
        SyncItemRow(
            label = "系统提示词",
            checked = items.systemPrompt,
            testTag = "sync-item-system_prompt",
        ) { items = items.copy(systemPrompt = it) }
        SyncItemRow(
            label = "人设卡",
            checked = items.personas,
            testTag = "sync-item-personas",
        ) { items = items.copy(personas = it) }
        SyncItemRow(
            label = "世界书",
            checked = items.worldbooks,
            testTag = "sync-item-worldbooks",
        ) { items = items.copy(worldbooks = it) }
        SyncItemRow(
            label = "主角卡",
            checked = items.userCards,
            testTag = "sync-item-user_cards",
        ) { items = items.copy(userCards = it) }
        SyncItemRow(
            label = "会话记录",
            checked = items.sessions,
            testTag = "sync-item-sessions",
        ) { items = items.copy(sessions = it) }
        SyncItemRow(
            label = "模型配置",
            checked = items.modelConfig,
            testTag = "sync-item-model_config",
        ) { items = items.copy(modelConfig = it) }

        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(
                onClick = {
                    state.syncNowWithSettings(url, username, appPassword, syncPassword, items)
                },
                enabled = !state.syncing,
                modifier = Modifier.testTag("sync-now"),
            ) { Text(if (state.syncing) "同步中…" else "同步") }
            Button(
                onClick = {
                    state.uploadWithSettings(url, username, appPassword, syncPassword, items)
                },
                enabled = !state.syncing,
                modifier = Modifier.testTag("sync-upload"),
            ) { Text("上传") }
            Button(
                onClick = {
                    state.downloadWithSettings(url, username, appPassword, syncPassword, items)
                },
                enabled = !state.syncing,
                modifier = Modifier.testTag("sync-download"),
            ) { Text("下载") }
        }
        state.syncStatus?.let {
            Text(it, modifier = Modifier.testTag("sync-status"))
        }
        state.syncError?.let {
            Text(
                it,
                color = MaterialTheme.colorScheme.error,
                modifier = Modifier.testTag("sync-error"),
            )
        }
    }
}

@Composable
private fun SyncItemRow(
    label: String,
    checked: Boolean,
    testTag: String,
    onChange: (Boolean) -> Unit,
) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Checkbox(
            checked = checked,
            onCheckedChange = onChange,
            modifier = Modifier.testTag(testTag),
        )
        Text(label, style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
private fun SkillSettings(state: AppState) {
    var sharedSkill by remember(state.promptSettings) {
        mutableStateOf(state.promptSettings.sharedSkill)
    }
    var skill by remember(state.promptSettings) {
        mutableStateOf(state.promptSettings.skill)
    }
    var minLevel by remember(state.promptSettings) {
        mutableStateOf(state.promptSettings.minVibrateLevel.toString())
    }
    var minSeconds by remember(state.promptSettings) {
        mutableStateOf(state.promptSettings.minVibrateSeconds.toString())
    }
    var heartbeatLevel by remember(state.promptSettings) {
        mutableStateOf(state.promptSettings.heartbeatLevel.toString())
    }
    Column(
        modifier = Modifier.padding(top = 12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            "修改后需点击对应保存按钮才会生效。",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(
                value = minLevel,
                onValueChange = { minLevel = it },
                label = { Text("最小震动等级") },
                singleLine = true,
                modifier = Modifier.weight(1f).testTag("min-vibrate-level"),
            )
            OutlinedTextField(
                value = minSeconds,
                onValueChange = { minSeconds = it },
                label = { Text("最小时长（秒）") },
                singleLine = true,
                modifier = Modifier.weight(1f).testTag("min-vibrate-seconds"),
            )
        }
        OutlinedTextField(
            value = heartbeatLevel,
            onValueChange = { heartbeatLevel = it },
            label = { Text("心跳震动强度") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("heartbeat-level"),
        )
        Button(
            onClick = {
                val level = minLevel.trim().toLongOrNull()
                val seconds = minSeconds.trim().toDoubleOrNull()
                val heartbeat = heartbeatLevel.trim().toLongOrNull()
                if (level != null && seconds != null && heartbeat != null) {
                    state.saveControlLimits(level, seconds, heartbeat)
                }
            },
            modifier = Modifier.testTag("save-control-limits"),
        ) { Text("保存控制限制") }
        OutlinedTextField(
            value = sharedSkill,
            onValueChange = { sharedSkill = it },
            label = { Text("共享控制规则") },
            modifier = Modifier.fillMaxWidth().height(140.dp).testTag("shared-skill-input"),
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(
                onClick = { state.saveSharedSkill(sharedSkill) },
                modifier = Modifier.testTag("save-shared-skill"),
            ) { Text("保存共享控制规则") }
            Button(
                onClick = {
                    state.resetSharedSkill()
                    sharedSkill = state.promptSettings.sharedSkill
                },
                modifier = Modifier.testTag("reset-shared-skill"),
            ) { Text("恢复默认") }
        }
        OutlinedTextField(
            value = skill,
            onValueChange = { skill = it },
            label = { Text("设备控制规则（Skill）") },
            modifier = Modifier.fillMaxWidth().height(140.dp).testTag("skill-input"),
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(
                onClick = { state.saveDeviceSkill(skill) },
                modifier = Modifier.testTag("save-device-skill"),
            ) { Text("保存设备控制规则") }
            Button(
                onClick = {
                    state.resetDeviceSkill()
                    skill = state.promptSettings.skill
                },
                modifier = Modifier.testTag("reset-device-skill"),
            ) { Text("恢复默认") }
        }
    }
}

@Composable
private fun SystemPromptSettings(state: AppState) {
    var systemPrompt by remember(state.promptSettings) {
        mutableStateOf(state.promptSettings.systemPrompt)
    }
    Column(
        modifier = Modifier.padding(top = 12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            "修改后需点击“保存系统提示词”才会生效。",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        OutlinedTextField(
            value = systemPrompt,
            onValueChange = { systemPrompt = it },
            label = { Text("系统提示词") },
            modifier = Modifier.fillMaxWidth().height(160.dp).testTag("system-prompt-input"),
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(
                onClick = { state.saveSystemPrompt(systemPrompt) },
                modifier = Modifier.testTag("save-system-prompt"),
            ) { Text("保存系统提示词") }
            Button(
                onClick = {
                    state.resetSystemPrompt()
                    systemPrompt = state.promptSettings.systemPrompt
                },
                modifier = Modifier.testTag("reset-system-prompt"),
            ) { Text("恢复默认") }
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
