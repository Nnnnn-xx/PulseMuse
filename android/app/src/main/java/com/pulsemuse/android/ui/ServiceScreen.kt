package com.pulsemuse.android.ui

import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.pulsemuse.android.AppState

private const val KEY_ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789"

private fun randomServiceKey(): String =
    (1..24).map { KEY_ALPHABET.random() }.joinToString("")

private fun buildServicePrompt(baseUrl: String, key: String): String {
    val base = baseUrl.trimEnd('/')
    val shownKey = key.ifBlank { "<鉴权密钥>" }
    return listOf(
        "你正在配置 PulseMuse 的本地接口服务。",
        "",
        "基础地址：$base",
        "鉴权：所有请求携带请求头 X-API-Key: $shownKey（兼容 Authorization: Bearer $shownKey）",
        "",
        "普通接口（与 MCP 共用同一端口）：",
        "- GET /status",
        "- POST /vibrate  {\"level\":25-100,\"seconds\":可选>=30}",
        "- POST /mode  {\"mode\":1-10}",
        "- POST /wave  {\"steps\":[{\"strength\":0-100,\"seconds\":>0}],\"loop\":false}",
        "- POST /stop",
        "- POST /heat  {\"on\":true}",
        "",
        "MCP 接口（同一端口）：",
        "- POST /mcp（Streamable HTTP，JSON-RPC 2.0）",
        "- 工具：vibrate(level, seconds?)、wave(steps, loop?)、stop()、get_status()",
        "",
        "请根据以上信息配置你的 HTTP/MCP 客户端。控制震动时单次持续至少 30 秒，避免用户还没读完回复就结束。",
    ).joinToString("\n")
}

@Composable
fun ServiceScreen(state: AppState) {
    val controller = state.device
    val colors = pulseColors
    val service = controller.service
    val portText = controller.servicePortText
    val listen = controller.serviceListenChoice
    val key = controller.serviceKeyText
    var localError by remember { mutableStateOf("") }
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current

    fun toggleService(enabled: Boolean) {
        val port = portText.trim().toIntOrNull()
        if (enabled && (port == null || port !in 1..65535)) {
            localError = "端口必须是 1–65535 的整数"
            return
        }
        localError = ""
        controller.setService(enabled, port, key.trim(), listen)
    }

    val effectivePort = if (service.enabled) {
        service.port
    } else {
        portText.trim().toIntOrNull() ?: service.port
    }
    val base = (
        if (service.enabled && service.urls.isNotEmpty()) {
            service.urls.first()
        } else {
            "http://127.0.0.1:$effectivePort"
        }
        ).trimEnd('/')
    val prompt = buildServicePrompt(base, key)
    val message = localError.ifEmpty { service.error ?: "" }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(
            "接口服务",
            style = MaterialTheme.typography.headlineSmall,
            fontWeight = FontWeight.SemiBold,
        )

        PulseCard(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        "服务配置",
                        style = MaterialTheme.typography.titleMedium,
                        modifier = Modifier.weight(1f),
                    )
                    Switch(
                        checked = service.enabled,
                        onCheckedChange = { toggleService(it) },
                        enabled = !controller.serviceBusy,
                        modifier = Modifier.testTag("service-toggle"),
                    )
                }
                Text(
                    "开启后同一端口同时提供普通接口与 MCP 接口；关闭时仅本程序可控制。默认仅监听本机回环地址；鉴权密钥至少 16 个字符，失败次数过多会临时限速。选择「所有网卡」后服务以明文 HTTP 暴露到局域网，密钥与指令可被同网段嗅探，仅建议在可信网络使用。",
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.muted,
                )
                OutlinedTextField(
                    value = portText,
                    onValueChange = { newValue ->
                        controller.updateServicePort(newValue.filter(Char::isDigit).take(5))
                        localError = ""
                    },
                    enabled = !service.enabled,
                    label = { Text("端口") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth().testTag("service-port-input"),
                )
                Text("监听地址", style = MaterialTheme.typography.labelLarge)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(
                        selected = listen == "127.0.0.1",
                        onClick = {
                            controller.updateServiceListen("127.0.0.1")
                            localError = ""
                        },
                        enabled = !service.enabled,
                        label = { Text("仅本机") },
                        modifier = Modifier.testTag("service-listen-local"),
                    )
                    FilterChip(
                        selected = listen == "0.0.0.0",
                        onClick = {
                            controller.updateServiceListen("0.0.0.0")
                            localError = ""
                        },
                        enabled = !service.enabled,
                        label = { Text("所有网卡") },
                        modifier = Modifier.testTag("service-listen-all"),
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    OutlinedTextField(
                        value = key,
                        onValueChange = {
                            controller.updateServiceKey(it)
                            localError = ""
                        },
                        enabled = !service.enabled,
                        label = { Text("鉴权密钥") },
                        singleLine = true,
                        modifier = Modifier.weight(1f).testTag("service-key-input"),
                    )
                    PulseOutlinedButton(
                        onClick = {
                            clipboard.setText(AnnotatedString(key))
                            Toast.makeText(context, "已复制", Toast.LENGTH_SHORT).show()
                        },
                        enabled = key.isNotBlank(),
                        modifier = Modifier.testTag("service-copy-key"),
                    ) {
                        Text("复制")
                    }
                    PulseOutlinedButton(
                        onClick = {
                            controller.updateServiceKey(randomServiceKey())
                            localError = ""
                        },
                        enabled = !service.enabled,
                        modifier = Modifier.testTag("service-gen-key"),
                    ) {
                        Text("随机生成")
                    }
                }
                if (service.enabled) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        modifier = Modifier.testTag("service-live"),
                    ) {
                        Box(
                            modifier = Modifier
                                .size(8.dp)
                                .background(colors.ok, CircleShape),
                        )
                        Text("服务运行中", style = MaterialTheme.typography.labelLarge)
                    }
                    Text(
                        base,
                        style = MaterialTheme.typography.bodySmall,
                        fontFamily = FontFamily.Monospace,
                        color = colors.accent,
                        modifier = Modifier.testTag("service-url"),
                    )
                    Text(
                        "$base/mcp",
                        style = MaterialTheme.typography.bodySmall,
                        fontFamily = FontFamily.Monospace,
                        color = colors.accent,
                        modifier = Modifier.testTag("service-mcp-url"),
                    )
                }
                if (message.isNotEmpty()) {
                    Text(
                        message,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.testTag("service-error"),
                    )
                }
            }
        }

        PulseCard(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text("接口说明", style = MaterialTheme.typography.titleMedium)
                Text(
                    "同一端口同时提供普通接口：/status、/vibrate、/mode、/wave、/stop、/heat；以及 MCP 接口：/mcp（Streamable HTTP）。调用时在请求头携带 X-API-Key（兼容 Authorization: Bearer）。选择「所有网卡」后，同一局域网的设备可通过下方地址访问。",
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.muted,
                )
            }
        }

        PulseCard(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text("AI 接入提示词", style = MaterialTheme.typography.titleMedium)
                Text(
                    "复制后发给 AI，让它知道如何配置和调用接口。",
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.muted,
                )
                Surface(
                    shape = RoundedCornerShape(14.dp),
                    color = colors.surface2,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        prompt,
                        style = MaterialTheme.typography.bodySmall,
                        fontFamily = FontFamily.Monospace,
                        modifier = Modifier.padding(12.dp).testTag("service-prompt"),
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.End,
                ) {
                    PulseButton(
                        onClick = {
                            clipboard.setText(AnnotatedString(prompt))
                            Toast.makeText(context, "已复制", Toast.LENGTH_SHORT).show()
                        },
                        modifier = Modifier.testTag("service-copy-prompt"),
                    ) {
                        Text("复制提示词")
                    }
                }
            }
        }
    }
}
