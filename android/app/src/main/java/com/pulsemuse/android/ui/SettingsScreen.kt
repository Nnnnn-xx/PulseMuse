package com.pulsemuse.android.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.ExpandLess
import androidx.compose.material.icons.outlined.ExpandMore
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.pulsemuse.android.AppState
import com.pulsemuse.core.AppTheme
import com.pulsemuse.core.DeviceSkillSetting

enum class SettingsGroupKey {
    GENERAL,
    MODEL,
    DIALOG_MEMORY,
    WEBDAV,
    CONTENT,
    ABOUT,
}

data class SettingsGroup(
    val key: SettingsGroupKey,
    val title: String,
    val summary: String,
)

val SETTINGS_GROUPS = listOf(
    SettingsGroup(SettingsGroupKey.GENERAL, "通用", "外观"),
    SettingsGroup(SettingsGroupKey.MODEL, "模型与角色", "供应商、模型列表与角色分配"),
    SettingsGroup(SettingsGroupKey.DIALOG_MEMORY, "对话与记忆", "上下文与记忆、系统提示词、共享控制规则、控制规则"),
    SettingsGroup(SettingsGroupKey.WEBDAV, "同步", "WebDAV 同步"),
    SettingsGroup(SettingsGroupKey.CONTENT, "内容", "主角卡、人设、世界书与 AI 写卡"),
    SettingsGroup(SettingsGroupKey.ABOUT, "关于", "版本与应用私有目录"),
)

private val THEME_OPTIONS = listOf(
    AppTheme.LIGHT to "浅色",
    AppTheme.DARK to "深色",
    AppTheme.SYSTEM to "跟随系统",
)

@Composable
fun SettingsScreen(state: AppState) {
    val colors = pulseColors
    LaunchedEffect(Unit) { state.refreshPromptSettings() }
    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 16.dp, vertical = 16.dp)
            .testTag("screen-settings"),
        verticalArrangement = Arrangement.spacedBy(10.dp),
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
    val colors = pulseColors
    var expanded by remember { mutableStateOf(false) }
    PulseCard(modifier = Modifier.fillMaxWidth().testTag("settings-group-${group.title}")) {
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
                        color = colors.muted,
                        modifier = Modifier.padding(top = 4.dp),
                    )
                }
                Icon(
                    if (expanded) Icons.Outlined.ExpandLess else Icons.Outlined.ExpandMore,
                    contentDescription = if (expanded) "收起" else "展开",
                    tint = colors.accent,
                )
            }
            if (expanded) {
                HorizontalDivider(
                    modifier = Modifier.padding(top = 8.dp),
                    color = colors.borderSoft,
                )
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
                        SettingsSubsection("共享控制规则") {
                            SharedSkillSettings(state)
                        }
                        SettingsSubsection("控制规则") {
                            ControlSkillSettings(state)
                        }
                    }
                    SettingsGroupKey.WEBDAV -> WebDavSettings(state)
                    SettingsGroupKey.CONTENT -> {
                        Column(modifier = Modifier.padding(top = 12.dp)) {
                            RoleLibrarySection(state.ai)
                        }
                    }
                    SettingsGroupKey.ABOUT -> AboutDetails(state)
                }
            }
        }
    }
}

@Composable
private fun SettingsSubsection(title: String, content: @Composable () -> Unit) {
    val colors = pulseColors
    Surface(
        modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
        shape = RoundedCornerShape(10.dp),
        color = colors.surface2,
        border = BorderStroke(1.dp, colors.borderSoft),
    ) {
        Column(modifier = Modifier.padding(12.dp)) {
            Text(title, style = MaterialTheme.typography.titleSmall, color = colors.fg)
            Column(modifier = Modifier.padding(top = 4.dp)) {
                content()
            }
        }
    }
}

@Composable
private fun ThemeSelector(state: AppState) {
    val colors = pulseColors
    Column(modifier = Modifier.padding(top = 12.dp)) {
        Text("界面主题", style = MaterialTheme.typography.labelLarge)
        Text(
            "选择后立即生效。",
            style = MaterialTheme.typography.bodySmall,
            color = colors.muted,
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
        Text(
            "主题色",
            style = MaterialTheme.typography.labelLarge,
            modifier = Modifier.padding(top = 16.dp),
        )
        Text(
            "浅色与深色模式下都可选粉色或浅蓝。",
            style = MaterialTheme.typography.bodySmall,
            color = colors.muted,
        )
        Row(
            modifier = Modifier.padding(top = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            val dark = colors.dark
            val swatches = listOf(
                AccentChoice.PINK to listOf(
                    if (dark) Color(0xFFD59CB5) else Color(0xFFB51F55),
                    if (dark) Color(0xFFE9C8D7) else Color(0xFFE7C1D1),
                    if (dark) Color(0xFFE8C4B2) else Color(0xFFF0C9B8),
                ),
                AccentChoice.BLUE to listOf(
                    if (dark) Color(0xFF6EA8FF) else Color(0xFF2563EB),
                    if (dark) Color(0xFFB9D2FF) else Color(0xFFB9CDF7),
                    if (dark) Color(0xFFCDBAF5) else Color(0xFFD6C9F2),
                ),
            )
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                swatches.forEach { (choice, swatchColors) ->
                    val selected = state.accent == choice
                    Box(
                        modifier = Modifier
                            .size(52.dp)
                            .border(
                                width = 2.dp,
                                color = if (selected) colors.fg else Color.Transparent,
                                shape = CircleShape,
                            )
                            .padding(4.dp)
                            .clip(CircleShape)
                            .clickable { state.selectAccent(choice) }
                            .testTag("accent-${choice.value}"),
                        contentAlignment = Alignment.Center,
                    ) {
                        Canvas(modifier = Modifier.fillMaxSize()) {
                            // Left half = theme accent; right half split evenly across the auxiliary tints.
                            val accentColor = swatchColors.first()
                            val auxColors = swatchColors.drop(1)
                            drawArc(color = accentColor, startAngle = 90f, sweepAngle = 180f, useCenter = true)
                            if (auxColors.isNotEmpty()) {
                                val slice = 180f / auxColors.size
                                auxColors.forEachIndexed { index, color ->
                                    drawArc(
                                        color = color,
                                        startAngle = 270f + index * slice,
                                        sweepAngle = slice,
                                        useCenter = true,
                                    )
                                }
                            }
                        }
                        if (selected) {
                            Box(
                                modifier = Modifier
                                    .size(24.dp)
                                    .clip(CircleShape)
                                    .background(Color(0x6B151217)),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(
                                    imageVector = Icons.Outlined.Check,
                                    contentDescription = "已选择",
                                    tint = Color.White,
                                    modifier = Modifier.size(16.dp),
                                )
                            }
                        }
                    }
                }
            }
        }
        state.accentError?.let { message ->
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
    val colors = pulseColors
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
            color = colors.muted,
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
            PulseButton(
                onClick = { state.saveSyncSettings(url, username, appPassword, items) },
                modifier = Modifier.testTag("webdav-save"),
            ) { Text("保存配置") }
            PulseButton(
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
        PulseButton(
            onClick = { state.saveSyncPassword(syncPassword) },
            modifier = Modifier.testTag("sync-password-save"),
        ) { Text("保存同步密码") }

        Text("同步项", style = MaterialTheme.typography.labelLarge)
        Text(
            "同步项和 WebDAV 连接信息需点击“保存配置”后生效；同步、上传、下载都会使用当前填写内容，不会自动同步。" +
                "注意：同步会覆盖本地的 Skill、系统提示词、模型配置（按勾选项），请只连接可信的 WebDAV 账号。",
            style = MaterialTheme.typography.bodySmall,
            color = colors.muted,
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
            PulseButton(
                onClick = {
                    state.syncNowWithSettings(url, username, appPassword, syncPassword, items)
                },
                enabled = !state.syncing,
                modifier = Modifier.testTag("sync-now"),
            ) { Text(if (state.syncing) "同步中…" else "同步") }
            PulseButton(
                onClick = {
                    state.uploadWithSettings(url, username, appPassword, syncPassword, items)
                },
                enabled = !state.syncing,
                modifier = Modifier.testTag("sync-upload"),
            ) { Text("上传") }
            PulseButton(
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
    val colors = pulseColors
    Row(verticalAlignment = Alignment.CenterVertically) {
        Checkbox(
            checked = checked,
            onCheckedChange = onChange,
            modifier = Modifier.testTag(testTag),
        )
        Text(label, style = MaterialTheme.typography.bodySmall, color = colors.fg)
    }
}

@Composable
private fun SharedSkillSettings(state: AppState) {
    val colors = pulseColors
    var sharedSkill by remember(state.promptSettings) {
        mutableStateOf(state.promptSettings.sharedSkill)
    }
    Column(
        modifier = Modifier.padding(top = 12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            "修改后需点击对应保存按钮才会生效。",
            style = MaterialTheme.typography.bodySmall,
            color = colors.muted,
        )
        OutlinedTextField(
            value = sharedSkill,
            onValueChange = { sharedSkill = it },
            label = { Text("共享控制规则") },
            modifier = Modifier.fillMaxWidth().height(140.dp).testTag("shared-skill-input"),
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            PulseButton(
                onClick = { state.saveSharedSkill(sharedSkill) },
                modifier = Modifier.testTag("save-shared-skill"),
            ) { Text("保存共享控制规则") }
            PulseButton(
                onClick = {
                    state.resetSharedSkill()
                    sharedSkill = state.promptSettings.sharedSkill
                },
                modifier = Modifier.testTag("reset-shared-skill"),
            ) { Text("恢复默认") }
        }
    }
}

@Composable
private fun ControlSkillSettings(state: AppState) {
    val colors = pulseColors
    val settings = state.promptSettings
    val devices = settings.deviceSkills.ifEmpty {
        listOf(
            DeviceSkillSetting(
                kind = settings.activeDeviceKind.ifBlank { "tfrock" },
                name = "TF-ROCK",
                skill = settings.skill,
                defaultSkill = settings.defaultSkill,
                active = true,
            ),
        )
    }
    var selectedKind by remember(settings.activeDeviceKind) {
        mutableStateOf(
            settings.activeDeviceKind.takeIf { kind -> devices.any { it.kind == kind } }
                ?: devices.first().kind,
        )
    }
    val selectedDevice = devices.firstOrNull { it.kind == selectedKind } ?: devices.first()
    var skill by remember(selectedKind, settings) {
        mutableStateOf(selectedDevice.skill)
    }
    var menuOpen by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    var minLevel by remember(settings) {
        mutableStateOf(settings.minVibrateLevel.toString())
    }
    var minSeconds by remember(settings) {
        mutableStateOf(settings.minVibrateSeconds.toString())
    }
    var heartbeatLevel by remember(settings) {
        mutableStateOf(settings.heartbeatLevel.toString())
    }
    Column(
        modifier = Modifier.padding(top = 12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            "修改后需点击对应保存按钮才会生效。安全下限：最小震动等级不低于 10，最小时长不低于 5 秒；" +
                "设备控制规则按设备类型分别保存，每轮主对话会按当前连接的设备类型注入对应规则；" +
                "开启同步后 WebDAV 上的 Skill / 系统提示词会覆盖本地内容。",
            style = MaterialTheme.typography.bodySmall,
            color = colors.muted,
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
        PulseButton(
            onClick = {
                val level = minLevel.trim().toLongOrNull()
                val seconds = minSeconds.trim().toDoubleOrNull()
                val heartbeat = heartbeatLevel.trim().toLongOrNull()
                if (level != null && level in 10L..100L && seconds != null && seconds >= 5.0 &&
                    heartbeat != null && heartbeat in 1L..100L
                ) {
                    state.saveControlLimits(level, seconds, heartbeat)
                }
            },
            modifier = Modifier.testTag("save-control-limits"),
        ) { Text("保存控制限制") }
        Text(
            "设备控制规则（Skill）",
            style = MaterialTheme.typography.labelLarge,
            color = colors.fg,
        )
        Box(modifier = Modifier.fillMaxWidth()) {
            PulseButton(
                onClick = {
                    query = ""
                    menuOpen = true
                },
                modifier = Modifier.fillMaxWidth().testTag("device-skill-picker"),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(selectedDevice.name, modifier = Modifier.weight(1f))
                    if (selectedDevice.active) {
                        Text(
                            "当前设备",
                            style = MaterialTheme.typography.labelSmall,
                            color = colors.muted,
                        )
                    }
                    Text("▾")
                }
            }
            DropdownMenu(
                expanded = menuOpen,
                onDismissRequest = { menuOpen = false },
                modifier = Modifier.widthIn(min = 260.dp),
            ) {
                OutlinedTextField(
                    value = query,
                    onValueChange = { query = it },
                    placeholder = { Text("搜索设备") },
                    singleLine = true,
                    modifier = Modifier
                        .padding(horizontal = 8.dp, vertical = 4.dp)
                        .widthIn(min = 240.dp)
                        .testTag("device-skill-search"),
                )
                val filtered = devices.filter { device ->
                    val text = query.trim()
                    text.isBlank() ||
                        device.name.contains(text, ignoreCase = true) ||
                        device.kind.contains(text, ignoreCase = true)
                }
                if (filtered.isEmpty()) {
                    Text(
                        "没有匹配的设备",
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.muted,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                    )
                }
                filtered.forEach { device ->
                    DropdownMenuItem(
                        text = {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                Text(device.name)
                                Text(
                                    device.kind,
                                    style = MaterialTheme.typography.labelSmall,
                                    color = colors.muted,
                                )
                                if (device.active) {
                                    Text(
                                        "当前设备",
                                        style = MaterialTheme.typography.labelSmall,
                                        color = colors.accent,
                                    )
                                }
                            }
                        },
                        onClick = {
                            selectedKind = device.kind
                            menuOpen = false
                        },
                        modifier = Modifier.testTag("device-skill-option-${device.kind}"),
                    )
                }
            }
        }
        OutlinedTextField(
            value = skill,
            onValueChange = { skill = it },
            label = { Text("设备控制规则（Skill）") },
            modifier = Modifier.fillMaxWidth().height(140.dp).testTag("skill-input"),
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            PulseButton(
                onClick = { state.saveDeviceSkill(selectedKind, skill) },
                modifier = Modifier.testTag("save-device-skill"),
            ) { Text("保存设备控制规则") }
            PulseButton(
                onClick = {
                    state.resetDeviceSkill(selectedKind)
                    skill = state.promptSettings.deviceSkills
                        .firstOrNull { it.kind == selectedKind }?.skill
                        ?: ""
                },
                modifier = Modifier.testTag("reset-device-skill"),
            ) { Text("恢复默认") }
        }
    }
}

@Composable
private fun SystemPromptSettings(state: AppState) {
    val colors = pulseColors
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
            color = colors.muted,
        )
        OutlinedTextField(
            value = systemPrompt,
            onValueChange = { systemPrompt = it },
            label = { Text("系统提示词") },
            modifier = Modifier.fillMaxWidth().height(160.dp).testTag("system-prompt-input"),
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            PulseButton(
                onClick = { state.saveSystemPrompt(systemPrompt) },
                modifier = Modifier.testTag("save-system-prompt"),
            ) { Text("保存系统提示词") }
            PulseButton(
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
    val colors = pulseColors
    Column(modifier = Modifier.padding(top = 8.dp)) {
        Text(
            "核心版本：${state.coreVersion}",
            style = MaterialTheme.typography.bodySmall,
            color = colors.muted,
        )
        Text(
            "配置路径：${state.configPath}",
            style = MaterialTheme.typography.bodySmall,
            color = colors.muted,
        )
    }
}
