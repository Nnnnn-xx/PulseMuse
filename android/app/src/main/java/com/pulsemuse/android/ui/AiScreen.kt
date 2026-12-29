package com.pulsemuse.android.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.pulsemuse.android.AppState
import com.pulsemuse.android.ChatMessage
import kotlinx.coroutines.launch

@Composable
fun AiScreen(state: AppState) {
    val ai = state.ai
    val scope = rememberCoroutineScope()
    var input by rememberSaveable { mutableStateOf("") }
    var showMemory by rememberSaveable { mutableStateOf(false) }

    LaunchedEffect(Unit) {
        ai.ensureSession()
    }

    if (showMemory) {
        MemoryScreen(state, onBack = { showMemory = false })
        return
    }

    Column(modifier = Modifier.fillMaxSize().testTag("screen-ai")) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                "AI 对话",
                style = MaterialTheme.typography.titleLarge,
                modifier = Modifier.weight(1f),
            )
            TextButton(
                onClick = { showMemory = true },
                modifier = Modifier.testTag("ai-open-memory"),
            ) {
                Text("记忆表")
            }
            TextButton(
                onClick = { ai.createDefaultSession() },
                modifier = Modifier.testTag("ai-new-session"),
            ) {
                Text("新建会话")
            }
        }

        if (ai.activeSessionId == null) {
            Column(
                modifier = Modifier.fillMaxSize().padding(24.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                Text("还没有会话", style = MaterialTheme.typography.titleMedium)
                Text(
                    "创建会话后即可开始角色扮演对话。",
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.padding(top = 8.dp),
                )
                Button(
                    onClick = { ai.createDefaultSession() },
                    modifier = Modifier.padding(top = 16.dp).testTag("ai-create-session"),
                ) {
                    Text("开始新会话")
                }
            }
        } else {
            LazyColumn(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp)
                    .testTag("ai-messages"),
                verticalArrangement = Arrangement.spacedBy(8.dp),
                contentPadding = PaddingValues(vertical = 8.dp),
            ) {
                items(ai.messages, key = { it.id }) { message ->
                    MessageBubble(message)
                }
                if (ai.isStreaming) {
                    item(key = "streaming") {
                        MessageBubble(
                            message = ChatMessage(
                                id = -1,
                                role = "assistant",
                                content = ai.streamingText ?: "",
                                isOpening = false,
                                hasControl = false,
                            ),
                            streaming = true,
                        )
                    }
                }
            }

            ai.chatError?.let { error ->
                Text(
                    error,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier
                        .padding(horizontal = 16.dp, vertical = 4.dp)
                        .testTag("ai-chat-error"),
                )
            }

            Row(
                modifier = Modifier.fillMaxWidth().padding(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                OutlinedTextField(
                    value = input,
                    onValueChange = { input = it },
                    modifier = Modifier.weight(1f).testTag("ai-input"),
                    placeholder = { Text("输入消息…") },
                    maxLines = 4,
                )
                if (ai.isStreaming) {
                    TextButton(
                        onClick = { scope.launch { ai.stopGeneration() } },
                        modifier = Modifier.padding(start = 8.dp).testTag("ai-stop"),
                    ) {
                        Text("停止")
                    }
                } else {
                    Button(
                        onClick = {
                            val text = input
                            input = ""
                            scope.launch { ai.sendMessage(text) }
                        },
                        enabled = input.isNotBlank(),
                        modifier = Modifier.padding(start = 8.dp).testTag("ai-send"),
                    ) {
                        Text("发送")
                    }
                }
            }
        }
    }
}

@Composable
fun MessageBubble(message: ChatMessage, streaming: Boolean = false) {
    val isUser = message.role == "user"
    val bubbleColor = if (isUser) {
        MaterialTheme.colorScheme.primary
    } else {
        MaterialTheme.colorScheme.surfaceVariant
    }
    val contentColor = if (isUser) {
        MaterialTheme.colorScheme.onPrimary
    } else {
        MaterialTheme.colorScheme.onSurface
    }
    val shape = RoundedCornerShape(
        topStart = if (isUser) 16.dp else 4.dp,
        topEnd = if (isUser) 4.dp else 16.dp,
        bottomStart = 16.dp,
        bottomEnd = 16.dp,
    )
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .testTag(if (isUser) "ai-message-user" else "ai-message-assistant"),
        horizontalArrangement = if (isUser) Arrangement.End else Arrangement.Start,
    ) {
        Surface(
            modifier = Modifier
                .widthIn(max = 320.dp)
                .testTag(if (isUser) "bubble-user" else "bubble-assistant"),
            shape = shape,
            color = bubbleColor,
            border = if (isUser) {
                null
            } else {
                BorderStroke(
                    1.dp,
                    if (message.hasControl) {
                        MaterialTheme.colorScheme.tertiary
                    } else {
                        MaterialTheme.colorScheme.outlineVariant
                    },
                )
            },
        ) {
            Box(modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp)) {
                if (streaming && message.content.isEmpty()) {
                    Text(
                        "正在生成…",
                        color = contentColor.copy(alpha = 0.7f),
                        style = MaterialTheme.typography.bodySmall,
                    )
                } else {
                    MarkdownContent(
                        text = message.content,
                        contentColor = contentColor,
                        dialogueColor = if (isUser) contentColor else MaterialTheme.colorScheme.primary,
                        actionColor = if (isUser) {
                            contentColor.copy(alpha = 0.85f)
                        } else {
                            MaterialTheme.colorScheme.tertiary
                        },
                        linkColor = if (isUser) contentColor else MaterialTheme.colorScheme.primary,
                        codeBackground = if (isUser) {
                            contentColor.copy(alpha = 0.2f)
                        } else {
                            MaterialTheme.colorScheme.surface
                        },
                        highlightColor = if (isUser) {
                            contentColor.copy(alpha = 0.25f)
                        } else {
                            Color(0x47FACC15)
                        },
                    )
                }
            }
        }
    }
}
