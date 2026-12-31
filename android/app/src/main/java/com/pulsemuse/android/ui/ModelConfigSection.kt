package com.pulsemuse.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.pulsemuse.android.AiSnapshot
import com.pulsemuse.android.AiState
import com.pulsemuse.android.ProviderConfig
import kotlinx.coroutines.launch

internal val EFFORT_OPTIONS = listOf(
    "none" to "无",
    "low" to "低",
    "medium" to "中",
    "high" to "高",
)

internal fun effortLabel(effort: String): String =
    EFFORT_OPTIONS.firstOrNull { it.first == effort }?.second ?: effort

@Composable
fun ModelConfigSection(ai: AiState) {
    val snapshot = ai.snapshot
    var showAddDialog by remember { mutableStateOf(false) }
    var editingProvider by remember { mutableStateOf<ProviderConfig?>(null) }

    Column(
        modifier = Modifier.padding(top = 12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        ai.configError?.let { error ->
            Text(
                error,
                color = MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.testTag("model-config-error"),
            )
        }

        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                "供应商",
                style = MaterialTheme.typography.labelLarge,
                modifier = Modifier.weight(1f),
            )
            TextButton(
                onClick = { showAddDialog = true },
                modifier = Modifier.testTag("provider-add"),
            ) {
                Text("添加供应商")
            }
        }
        if (snapshot.providers.isEmpty()) {
            Text("尚未添加供应商", style = MaterialTheme.typography.bodySmall)
        }
        snapshot.providers.forEach { provider ->
            PulseCard(modifier = Modifier.fillMaxWidth().testTag("provider-${provider.id}")) {
                Column(modifier = Modifier.padding(12.dp)) {
                    Text(provider.name, style = MaterialTheme.typography.titleSmall)
                    Text(provider.baseUrl, style = MaterialTheme.typography.bodySmall)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        TextButton(
                            onClick = { editingProvider = provider },
                            modifier = Modifier.testTag("provider-edit-${provider.id}"),
                        ) {
                            Text("编辑")
                        }
                        TextButton(
                            onClick = { ai.deleteProvider(provider.id) },
                            modifier = Modifier.testTag("provider-delete-${provider.id}"),
                        ) {
                            Text("删除")
                        }
                    }
                }
            }
        }

        Text("模型列表", style = MaterialTheme.typography.labelLarge)
        Text(
            "移除模型后立即生效。",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (snapshot.models.isEmpty()) {
            Text("尚未勾选模型", style = MaterialTheme.typography.bodySmall)
        }
        snapshot.models.forEach { model ->
            Row(
                modifier = Modifier.fillMaxWidth().testTag("model-${model.id}"),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(model.model, style = MaterialTheme.typography.bodyMedium)
                    Text(model.providerName, style = MaterialTheme.typography.bodySmall)
                }
                TextButton(
                    onClick = { ai.removeModel(model.id) },
                    modifier = Modifier.testTag("model-remove-${model.id}"),
                ) {
                    Text("移除")
                }
            }
        }

        Text("角色模型", style = MaterialTheme.typography.labelLarge)
        Text(
            "选择模型或思考强度后立即生效。",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        RoleRow(ai, "chat", "主对话", snapshot)
        RoleRow(ai, "memory", "记忆整理", snapshot)
        RoleRow(ai, "assist", "辅助写卡", snapshot)
    }

    if (showAddDialog) {
        ProviderEditor(ai, provider = null, onDismiss = { showAddDialog = false })
    }
    editingProvider?.let { provider ->
        ProviderEditor(ai, provider = provider, onDismiss = { editingProvider = null })
    }
}

@Composable
internal fun MemorySettingsSection(ai: AiState, snapshot: AiSnapshot) {
    var interval by remember(snapshot.autoIntervalLayers) {
        mutableStateOf(snapshot.autoIntervalLayers.toString())
    }
    var refLayers by remember(snapshot.autoRefLayers) {
        mutableStateOf(snapshot.autoRefLayers.toString())
    }
    var budget by remember(snapshot.contextBudget) {
        mutableStateOf(snapshot.contextBudget.toString())
    }

    Column(
        modifier = Modifier.fillMaxWidth().testTag("memory-settings"),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("记忆整理设置", style = MaterialTheme.typography.labelLarge)
        Text(
            "修改后需点击“保存记忆设置”才会生效。",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        OutlinedTextField(
            value = interval,
            onValueChange = { interval = it },
            label = { Text("整理间隔（层）") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("memory-interval-input"),
        )
        OutlinedTextField(
            value = refLayers,
            onValueChange = { refLayers = it },
            label = { Text("参考层数（层）") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("memory-ref-input"),
        )
        OutlinedTextField(
            value = budget,
            onValueChange = { budget = it },
            label = { Text("上下文预算（tokens）") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("context-budget-input"),
        )
        PulseButton(
            onClick = {
                val intervalValue = interval.trim().toIntOrNull()
                val refValue = refLayers.trim().toIntOrNull()
                val budgetValue = budget.trim().toLongOrNull()
                if (intervalValue == null || refValue == null || budgetValue == null) {
                    ai.saveMemorySettings(0, 0, 0)
                } else {
                    ai.saveMemorySettings(intervalValue, refValue, budgetValue)
                }
            },
            modifier = Modifier.testTag("save-memory-settings"),
        ) {
            Text("保存记忆设置")
        }
    }
}

@Composable
private fun RoleRow(ai: AiState, key: String, label: String, snapshot: AiSnapshot) {
    val selection = snapshot.roles.role(key)
    val selectedModel = snapshot.models.firstOrNull { it.id == selection.modelId }
    var expanded by remember { mutableStateOf(false) }

    Column(
        modifier = Modifier.fillMaxWidth().testTag("role-$key"),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(label, style = MaterialTheme.typography.bodyMedium)
        Box {
            PulseOutlinedButton(
                onClick = { expanded = true },
                modifier = Modifier.testTag("role-model-$key"),
            ) {
                Text(selectedModel?.model ?: "未选择模型")
            }
            DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
                DropdownMenuItem(
                    text = { Text("未选择模型") },
                    onClick = {
                        expanded = false
                        ai.setRole(key, null, selection.reasoningEffort)
                    },
                    modifier = Modifier.testTag("role-model-option-$key-none"),
                )
                snapshot.models.forEach { model ->
                    DropdownMenuItem(
                        text = { Text(model.model) },
                        onClick = {
                            expanded = false
                            ai.setRole(key, model.id, selection.reasoningEffort)
                        },
                        modifier = Modifier.testTag("role-model-option-$key-${model.id}"),
                    )
                }
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            EFFORT_OPTIONS.forEach { (effort, effortLabel) ->
                FilterChip(
                    selected = selection.reasoningEffort == effort,
                    onClick = { ai.setRole(key, selection.modelId, effort) },
                    label = { Text(effortLabel) },
                    modifier = Modifier.testTag("role-effort-$key-$effort"),
                )
            }
        }
    }
}

@Composable
private fun ProviderEditor(ai: AiState, provider: ProviderConfig?, onDismiss: () -> Unit) {
    var name by remember(provider) { mutableStateOf(provider?.name ?: "") }
    var baseUrl by remember(provider) { mutableStateOf(provider?.baseUrl ?: "") }
    var apiKey by remember(provider) { mutableStateOf(provider?.apiKey ?: "") }
    var fetchedModels by remember(provider) { mutableStateOf<List<String>>(emptyList()) }
    var checkedModels by remember(provider) { mutableStateOf<Set<String>>(emptySet()) }
    var modelFilter by remember(provider) { mutableStateOf("") }
    var fetching by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val existingModels = remember(provider, ai.snapshot.models) {
        ai.snapshot.models
            .filter { it.providerId == provider?.id }
            .map { it.model }
            .toSet()
    }

    val colors = pulseColors
    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Surface(
            modifier = Modifier
                .fillMaxWidth()
                .padding(16.dp)
                .imePadding()
                .testTag("provider-editor"),
            shape = RoundedCornerShape(12.dp),
            color = colors.surface,
            border = androidx.compose.foundation.BorderStroke(1.dp, colors.border),
            tonalElevation = 0.dp,
        ) {
            Column(
                modifier = Modifier
                    .padding(16.dp)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
            Text(
                if (provider == null) "添加供应商" else "编辑供应商",
                style = MaterialTheme.typography.titleSmall,
            )
            OutlinedTextField(
                value = name,
                onValueChange = { name = it },
                label = { Text("名称") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth().testTag("provider-name"),
            )
            OutlinedTextField(
                value = baseUrl,
                onValueChange = { baseUrl = it },
                label = { Text("Base URL") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth().testTag("provider-base-url"),
            )
            OutlinedTextField(
                value = apiKey,
                onValueChange = { apiKey = it },
                label = { Text("API Key") },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                modifier = Modifier.fillMaxWidth().testTag("provider-api-key"),
            )
            PulseButton(
                onClick = {
                    fetching = true
                    scope.launch {
                        val models = ai.fetchModels(baseUrl.trim(), apiKey.trim())
                        fetching = false
                        if (models != null) {
                            fetchedModels = models
                            checkedModels = existingModels.intersect(models.toSet())
                        }
                    }
                },
                enabled = !fetching && baseUrl.isNotBlank(),
                modifier = Modifier.testTag("provider-fetch-models"),
            ) {
                Text(if (fetching) "获取中…" else "获取模型")
            }
            ai.fetchError?.let { error ->
                Text(
                    error,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.testTag("provider-fetch-error"),
                )
            }
            if (fetchedModels.isNotEmpty()) {
                Text("勾选要加入模型列表的模型", style = MaterialTheme.typography.labelMedium)
                OutlinedTextField(
                    value = modelFilter,
                    onValueChange = { modelFilter = it },
                    label = { Text("搜索模型") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth().testTag("provider-model-search"),
                )
                val filteredModels = fetchedModels.filter {
                    modelFilter.isBlank() || it.contains(modelFilter.trim(), ignoreCase = true)
                }
                if (filteredModels.isEmpty()) {
                    Text(
                        "没有匹配的模型",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Column {
                    filteredModels.forEach { model ->
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Checkbox(
                                checked = model in checkedModels,
                                onCheckedChange = { checked ->
                                    checkedModels = if (checked) {
                                        checkedModels + model
                                    } else {
                                        checkedModels - model
                                    }
                                },
                                modifier = Modifier.testTag("provider-model-$model"),
                            )
                            Text(model, style = MaterialTheme.typography.bodySmall)
                        }
                    }
                }
            }
            ai.configError?.let { error ->
                Text(
                    error,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.testTag("provider-save-error"),
                )
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PulseButton(
                    onClick = {
                        val saved = ai.saveProvider(
                            provider?.id,
                            name.trim(),
                            baseUrl.trim(),
                            apiKey.trim(),
                            checkedModels.toList(),
                        )
                        if (saved) {
                            if (fetchedModels.isNotEmpty() && provider != null) {
                                ai.snapshot.models
                                    .filter {
                                        it.providerId == provider.id &&
                                            it.model !in checkedModels
                                    }
                                    .forEach { ai.removeModel(it.id) }
                            }
                            onDismiss()
                        }
                    },
                    modifier = Modifier.testTag("provider-save"),
                ) {
                    Text("保存")
                }
                TextButton(
                    onClick = onDismiss,
                    modifier = Modifier.testTag("provider-cancel"),
                ) {
                    Text("取消")
                }
            }
            }
        }
    }
}
