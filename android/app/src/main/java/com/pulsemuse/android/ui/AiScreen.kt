package com.pulsemuse.android.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material.icons.outlined.Menu
import androidx.compose.material.icons.outlined.Vibration
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.pulsemuse.android.AiState
import com.pulsemuse.android.AppState
import com.pulsemuse.android.ChatMessage
import com.pulsemuse.android.SessionSummary
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

@Composable
fun AiScreen(state: AppState) {
    val ai = state.ai
    val scope = rememberCoroutineScope()
    val input = state.aiDraftInput
    var showMemory by rememberSaveable { mutableStateOf(false) }
    var drawerOpen by remember { mutableStateOf(false) }
    var showNewSession by remember { mutableStateOf(false) }
    var showLibrary by remember { mutableStateOf(false) }
    var renameTarget by remember { mutableStateOf<SessionSummary?>(null) }
    var deleteTarget by remember { mutableStateOf<SessionSummary?>(null) }
    var hudExpanded by rememberSaveable { mutableStateOf(false) }
    var bottomBarHeight by remember { mutableStateOf(0.dp) }
    val density = LocalDensity.current
    val messageListState = rememberLazyListState()
    var visibleMessageCount by rememberSaveable(ai.activeSessionId) { mutableStateOf(10) }
    val visibleMessageStart = (ai.messages.size - visibleMessageCount).coerceAtLeast(0)
    val visibleMessages = ai.messages.subList(visibleMessageStart, ai.messages.size)
    val waveHistory = remember { WaveHistory() }
    val hudView = deriveDeviceHudView(state.device.state)
    RecordWaveHistory(
        active = hudView.active,
        strength = hudView.strength / 100f,
        history = waveHistory,
    )

    LaunchedEffect(Unit) {
        ai.ensureSession()
    }
    LaunchedEffect(Unit) {
        while (isActive) {
            state.device.refresh()
            delay(300)
        }
    }
    LaunchedEffect(ai.activeSessionId, ai.memoryRevision, ai.messages.size, ai.isStreaming) {
        if (ai.activeSessionId != null) ai.loadDeviceHudMemory()
    }
    LaunchedEffect(ai.activeSessionId, ai.messages.size, ai.isStreaming) {
        val lastIndex = visibleMessages.size - 1 + if (ai.isStreaming) 1 else 0
        if (lastIndex >= 0) messageListState.scrollToItem(lastIndex)
    }
    LaunchedEffect(
        messageListState.firstVisibleItemIndex,
        visibleMessages.size,
        ai.activeSessionId,
        ai.isStreaming,
    ) {
        if (messageListState.firstVisibleItemIndex <= 1 && visibleMessageStart > 0) {
            visibleMessageCount += 10
        } else if (
            !ai.isStreaming &&
            visibleMessageCount > 10 &&
            visibleMessages.isNotEmpty() &&
            messageListState.firstVisibleItemIndex >= visibleMessages.lastIndex - 1
        ) {
            visibleMessageCount = 10
            messageListState.scrollToItem((minOf(10, ai.messages.size) - 1).coerceAtLeast(0))
        }
    }

    if (showMemory) {
        MemoryScreen(state, onBack = { showMemory = false })
        return
    }

    val activeSession = ai.snapshot.sessions.firstOrNull { it.id == ai.activeSessionId }

    Box(modifier = Modifier.fillMaxSize()) {
        Column(modifier = Modifier.fillMaxSize().imePadding().testTag("screen-ai")) {
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton(
                    onClick = { drawerOpen = true },
                    modifier = Modifier.testTag("ai-open-drawer"),
                ) {
                    Icon(Icons.Outlined.Menu, contentDescription = "会话列表")
                }
                Text(
                    activeSession?.name ?: "AI 对话",
                    style = MaterialTheme.typography.titleLarge,
                    modifier = Modifier.weight(1f).testTag("ai-session-title"),
                )
                TextButton(
                    onClick = { showMemory = true },
                    modifier = Modifier.testTag("ai-open-memory"),
                ) {
                    Text("记忆表")
                }
                TextButton(
                    onClick = { showNewSession = true },
                    modifier = Modifier.testTag("ai-new-session"),
                ) {
                    Text("新建会话")
                }
            }

            ai.sessionError?.let { error ->
                Text(
                    error,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier
                        .padding(horizontal = 16.dp, vertical = 4.dp)
                        .testTag("ai-session-error"),
                )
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
                        onClick = { showNewSession = true },
                        modifier = Modifier.padding(top = 16.dp).testTag("ai-create-session"),
                    ) {
                        Text("开始新会话")
                    }
                }
            } else {
                BoxWithConstraints(modifier = Modifier.weight(1f).fillMaxWidth()) {
                    val fullPanelMaxHeight = maxHeight.coerceAtLeast(120.dp)
                    Column(modifier = Modifier.fillMaxSize()) {
                        LazyColumn(
                            state = messageListState,
                            modifier = Modifier
                                .weight(1f)
                                .fillMaxWidth()
                                .padding(horizontal = 12.dp)
                                .testTag("ai-messages"),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                            contentPadding = PaddingValues(vertical = 8.dp),
                        ) {
                            items(visibleMessages, key = { it.id }) { message ->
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

                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .onSizeChanged {
                                    bottomBarHeight = with(density) { it.height.toDp() }
                                },
                        ) {
                            if (ai.memoryBusy || ai.memoryError != null) {
                                Text(
                                    ai.memoryError ?: ai.memoryStatus ?: "正在整理记忆…",
                                    color = if (ai.memoryError != null) {
                                        MaterialTheme.colorScheme.error
                                    } else {
                                        MaterialTheme.colorScheme.primary
                                    },
                                    style = MaterialTheme.typography.labelSmall,
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .padding(horizontal = 12.dp, vertical = 4.dp)
                                        .testTag("ai-memory-status"),
                                )
                            }
                            MiniDeviceStatusBar(
                                controller = state.device,
                                tables = ai.deviceHudTables,
                                history = waveHistory,
                                onClick = { hudExpanded = !hudExpanded },
                            )

                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 8.dp, vertical = 6.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                OutlinedTextField(
                                    value = input,
                                    onValueChange = { state.aiDraftInput = it },
                                    modifier = Modifier.weight(1f).testTag("ai-input"),
                                    placeholder = { Text("输入消息…") },
                                    maxLines = 3,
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
                                            state.aiDraftInput = ""
                                            scope.launch { ai.sendMessage(text) }
                                        },
                                        enabled = input.isNotBlank() && !ai.memoryBusy,
                                        modifier = Modifier.padding(start = 8.dp).testTag("ai-send"),
                                    ) {
                                        Text("发送")
                                    }
                                }
                            }
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(4.dp),
                            ) {
                                TextButton(
                                    onClick = { state.toggleHeartbeat() },
                                    modifier = Modifier.height(32.dp).testTag("heartbeat-btn"),
                                ) {
                                    Text(if (state.heartbeatOn) "停止心跳" else "启动心跳")
                                }
                                val heartbeatText = state.heartbeatError
                                    ?: if (state.heartbeatOn) "心跳中 · 强度 ${state.promptSettings.heartbeatLevel}" else null
                                if (heartbeatText != null) {
                                    Text(
                                        heartbeatText,
                                        style = MaterialTheme.typography.labelSmall,
                                        color = if (state.heartbeatError != null) {
                                            MaterialTheme.colorScheme.error
                                        } else {
                                            MaterialTheme.colorScheme.primary
                                        },
                                        modifier = Modifier.testTag("heartbeat-status"),
                                    )
                                }
                            }
                        }
                    }

                    if (hudExpanded) {
                        FullDeviceStatusBar(
                            controller = state.device,
                            tables = ai.deviceHudTables,
                            history = waveHistory,
                            onCollapse = { hudExpanded = false },
                            modifier = Modifier
                                .align(Alignment.BottomCenter)
                                .padding(bottom = bottomBarHeight)
                                .heightIn(max = fullPanelMaxHeight),
                        )
                    }
                }
            }
        }

        if (drawerOpen) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(Color.Black.copy(alpha = 0.32f))
                    .clickable { drawerOpen = false },
            )
            Surface(
                modifier = Modifier
                    .fillMaxHeight()
                    .width(300.dp)
                    .align(Alignment.CenterStart)
                    .pointerInput(Unit) { detectTapGestures { } }
                    .testTag("session-drawer-sheet"),
                tonalElevation = 3.dp,
            ) {
                SessionDrawerContent(
                    ai = ai,
                    onSelect = { sessionId ->
                        ai.selectSession(sessionId)
                        drawerOpen = false
                    },
                    onNew = {
                        showNewSession = true
                        drawerOpen = false
                    },
                    onRename = { renameTarget = it },
                    onDelete = { deleteTarget = it },
                    onOpenLibrary = {
                        showLibrary = true
                        drawerOpen = false
                    },
                )
            }
        }

        if (showNewSession) {
            ModalOverlay(onDismiss = { showNewSession = false }) {
                NewSessionPanel(ai = ai, onDismiss = { showNewSession = false })
            }
        }
        if (showLibrary) {
            ModalOverlay(onDismiss = { showLibrary = false }) {
                RoleLibraryPanel(ai = ai, onDismiss = { showLibrary = false })
            }
        }
        renameTarget?.let { session ->
            ModalOverlay(onDismiss = { renameTarget = null }) {
                RenameSessionPanel(
                    ai = ai,
                    session = session,
                    onDismiss = { renameTarget = null },
                )
            }
        }
        deleteTarget?.let { session ->
            ModalOverlay(onDismiss = { deleteTarget = null }) {
                DeleteSessionPanel(
                    ai = ai,
                    session = session,
                    onDismiss = { deleteTarget = null },
                )
            }
        }
    }
}

@Composable
private fun ModalOverlay(onDismiss: () -> Unit, content: @Composable () -> Unit) {
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(Color.Black.copy(alpha = 0.32f))
            .clickable { onDismiss() },
    )
    Box(
        modifier = Modifier.fillMaxSize().padding(24.dp),
        contentAlignment = Alignment.Center,
    ) {
        Surface(
            modifier = Modifier
                .fillMaxWidth()
                .widthIn(max = 360.dp)
                .pointerInput(Unit) { detectTapGestures { } },
            shape = RoundedCornerShape(16.dp),
            tonalElevation = 6.dp,
        ) {
            content()
        }
    }
}

@Composable
private fun SessionDrawerContent(
    ai: AiState,
    onSelect: (Long) -> Unit,
    onNew: () -> Unit,
    onRename: (SessionSummary) -> Unit,
    onDelete: (SessionSummary) -> Unit,
    onOpenLibrary: () -> Unit,
) {
    Column(modifier = Modifier.fillMaxSize().padding(16.dp).testTag("session-drawer")) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                "会话",
                style = MaterialTheme.typography.titleLarge,
                modifier = Modifier.weight(1f),
            )
            TextButton(
                onClick = onNew,
                modifier = Modifier.testTag("drawer-new-session"),
            ) {
                Icon(Icons.Outlined.Add, contentDescription = null)
                Text("新建")
            }
        }
        TextButton(
            onClick = onOpenLibrary,
            modifier = Modifier.testTag("ai-open-library"),
        ) {
            Text("角色库（人设卡 / 主角卡 / 世界书）")
        }
        if (ai.snapshot.sessions.isEmpty()) {
            Text(
                "还没有会话",
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.padding(top = 12.dp),
            )
        }
        Column(modifier = Modifier.weight(1f).verticalScroll(rememberScrollState())) {
            ai.snapshot.sessions.forEach { session ->
                val selected = session.id == ai.activeSessionId
                Surface(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(vertical = 4.dp)
                        .clickable { onSelect(session.id) }
                        .testTag("drawer-session-${session.id}"),
                    shape = RoundedCornerShape(8.dp),
                    color = if (selected) {
                        MaterialTheme.colorScheme.secondaryContainer
                    } else {
                        MaterialTheme.colorScheme.surface
                    },
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(session.name, style = MaterialTheme.typography.bodyLarge)
                            val subtitle = listOfNotNull(
                                session.personaName.ifBlank { null },
                                session.userCardName,
                                session.worldbookName,
                            ).joinToString(" · ")
                            if (subtitle.isNotBlank()) {
                                Text(
                                    subtitle,
                                    style = MaterialTheme.typography.bodySmall,
                                )
                            }
                        }
                        IconButton(
                            onClick = { onRename(session) },
                            modifier = Modifier.testTag("drawer-rename-${session.id}"),
                        ) {
                            Icon(Icons.Outlined.Edit, contentDescription = "重命名")
                        }
                        IconButton(
                            onClick = { onDelete(session) },
                            modifier = Modifier.testTag("drawer-delete-${session.id}"),
                        ) {
                            Icon(Icons.Outlined.Delete, contentDescription = "删除")
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun NewSessionPanel(ai: AiState, onDismiss: () -> Unit) {
    var name by remember { mutableStateOf("") }
    var personaId by remember { mutableStateOf<Long?>(null) }
    var userCardId by remember { mutableStateOf<Long?>(null) }
    var worldbookId by remember { mutableStateOf<Long?>(null) }

    Column(
        modifier = Modifier
            .padding(16.dp)
            .heightIn(max = 520.dp)
            .verticalScroll(rememberScrollState())
            .testTag("new-session-dialog"),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text("新建会话", style = MaterialTheme.typography.titleLarge)
        OutlinedTextField(
            value = name,
            onValueChange = { name = it },
            label = { Text("会话名称（可选）") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("new-session-name"),
        )
        Text("人设卡（必选）", style = MaterialTheme.typography.labelLarge)
        if (ai.snapshot.personas.isEmpty()) {
            Text(
                "请先在角色库创建人设卡",
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.testTag("new-session-no-persona"),
            )
        }
        ai.snapshot.personas.forEach { persona ->
            FilterChip(
                modifier = Modifier.testTag("new-session-persona-${persona.id}"),
                selected = personaId == persona.id,
                onClick = { personaId = persona.id },
                label = { Text(persona.name) },
            )
        }
        Text("主角卡（必选）", style = MaterialTheme.typography.labelLarge)
        if (ai.snapshot.userCards.isEmpty()) {
            Text(
                "请先在角色库创建主角卡",
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.testTag("new-session-no-user-card"),
            )
        }
        ai.snapshot.userCards.forEach { card ->
            FilterChip(
                modifier = Modifier.testTag("new-session-user-card-${card.id}"),
                selected = userCardId == card.id,
                onClick = { userCardId = card.id },
                label = { Text(card.name) },
            )
        }
        Text("世界书（可选）", style = MaterialTheme.typography.labelLarge)
        FilterChip(
            modifier = Modifier.testTag("new-session-worldbook-none"),
            selected = worldbookId == null,
            onClick = { worldbookId = null },
            label = { Text("不选择") },
        )
        ai.snapshot.worldbooks.forEach { worldbook ->
            FilterChip(
                modifier = Modifier.testTag("new-session-worldbook-${worldbook.id}"),
                selected = worldbookId == worldbook.id,
                onClick = { worldbookId = worldbook.id },
                label = { Text(worldbook.name) },
            )
        }
        ai.sessionError?.let { error ->
            Text(
                error,
                color = MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.testTag("new-session-error"),
            )
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.End,
        ) {
            TextButton(
                onClick = onDismiss,
                modifier = Modifier.testTag("new-session-cancel"),
            ) {
                Text("取消")
            }
            TextButton(
                enabled = personaId != null && userCardId != null,
                onClick = {
                    val selectedPersona = personaId
                    val selectedUserCard = userCardId
                    if (selectedPersona != null && selectedUserCard != null) {
                        if (ai.createSession(name, selectedPersona, worldbookId, selectedUserCard)) {
                            onDismiss()
                        }
                    }
                },
                modifier = Modifier.testTag("new-session-confirm"),
            ) {
                Text("创建")
            }
        }
    }
}

@Composable
private fun RenameSessionPanel(
    ai: AiState,
    session: SessionSummary,
    onDismiss: () -> Unit,
) {
    var name by remember(session.id) { mutableStateOf(session.name) }

    Column(
        modifier = Modifier.padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("重命名会话", style = MaterialTheme.typography.titleLarge)
        OutlinedTextField(
            value = name,
            onValueChange = { name = it },
            label = { Text("会话名称") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("rename-session-input"),
        )
        ai.sessionError?.let { error ->
            Text(
                error,
                color = MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.testTag("rename-session-error"),
            )
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.End,
        ) {
            TextButton(
                onClick = onDismiss,
                modifier = Modifier.testTag("rename-session-cancel"),
            ) {
                Text("取消")
            }
            TextButton(
                onClick = {
                    if (ai.renameSession(session.id, name)) onDismiss()
                },
                modifier = Modifier.testTag("rename-session-confirm"),
            ) {
                Text("保存")
            }
        }
    }
}

@Composable
private fun DeleteSessionPanel(
    ai: AiState,
    session: SessionSummary,
    onDismiss: () -> Unit,
) {
    Column(
        modifier = Modifier.padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("删除会话", style = MaterialTheme.typography.titleLarge)
        Text("确定删除「${session.name}」吗？")
        ai.sessionError?.let { error ->
            Text(
                error,
                color = MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.testTag("delete-session-error"),
            )
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.End,
        ) {
            TextButton(
                onClick = onDismiss,
                modifier = Modifier.testTag("delete-session-cancel"),
            ) {
                Text("取消")
            }
            TextButton(
                onClick = {
                    if (ai.deleteSession(session.id)) onDismiss()
                },
                modifier = Modifier.testTag("delete-session-confirm"),
            ) {
                Text("删除")
            }
        }
    }
}

@Composable
private fun RoleLibraryPanel(ai: AiState, onDismiss: () -> Unit) {
    Column(
        modifier = Modifier
            .padding(16.dp)
            .heightIn(max = 520.dp)
            .verticalScroll(rememberScrollState())
            .testTag("role-library-dialog"),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("角色库", style = MaterialTheme.typography.titleLarge)
        RoleLibrarySection(ai)
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.End,
        ) {
            TextButton(
                onClick = onDismiss,
                modifier = Modifier.testTag("role-library-close"),
            ) {
                Text("关闭")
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
        val controlColor = if (MaterialTheme.colorScheme.surface.luminance() < 0.5f) {
            Color(0xFFFF7AB0)
        } else {
            Color(0xFFE83E8C)
        }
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
                        controlColor
                    } else {
                        MaterialTheme.colorScheme.outlineVariant
                    },
                )
            },
        ) {
            Box(modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp)) {
                Column {
                    if (!isUser && message.hasControl) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier
                                .padding(bottom = 4.dp)
                                .testTag("bubble-control-marker"),
                        ) {
                            Icon(
                                Icons.Outlined.Vibration,
                                contentDescription = null,
                                tint = controlColor,
                                modifier = Modifier.size(14.dp),
                            )
                            Text(
                                "已触发设备控制",
                                style = MaterialTheme.typography.labelSmall,
                                color = controlColor,
                                modifier = Modifier.padding(start = 4.dp),
                            )
                        }
                    }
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
}
