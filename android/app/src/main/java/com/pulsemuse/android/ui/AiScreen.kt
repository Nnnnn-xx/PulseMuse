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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.pulsemuse.android.AiControlRecord
import com.pulsemuse.android.AiState
import com.pulsemuse.android.AppState
import com.pulsemuse.android.ChatMessage
import com.pulsemuse.android.SessionSummary
import kotlin.math.roundToInt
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
    var controlDetail by remember { mutableStateOf<ChatMessage?>(null) }
    var hudExpanded by rememberSaveable { mutableStateOf(false) }
    var bottomBarHeight by remember { mutableStateOf(0.dp) }
    val density = LocalDensity.current
    val messageListState = rememberLazyListState()
    var visibleMessageCount by rememberSaveable(ai.activeSessionId) { mutableStateOf(10) }
    val visibleMessageStart = (ai.messages.size - visibleMessageCount).coerceAtLeast(0)
    val visibleMessages = ai.messages.subList(visibleMessageStart, ai.messages.size)
    val waveHistory = state.device.waveHistory
    val hudView = deriveDeviceHudView(state.device.state)
    val waveLevels = currentWaveLevels(state.device.state)
    RecordWaveHistory(
        active = hudView.active,
        stretch = waveLevels.first,
        vibeA = waveLevels.second,
        vibeB = waveLevels.third,
        history = waveHistory,
    )

    LaunchedEffect(Unit) {
        ai.ensureSession()
    }
    LaunchedEffect(ai.activeSessionId) {
        controlDetail = null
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
                modifier = Modifier
                    .fillMaxWidth()
                    .background(pulseColors.surface)
                    .padding(horizontal = 8.dp, vertical = 8.dp),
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
                    PulseButton(
                        onClick = { showNewSession = true },
                        modifier = Modifier.padding(top = 16.dp).testTag("ai-create-session"),
                    ) {
                        Text("开始新会话")
                    }
                }
            } else {
                BoxWithConstraints(modifier = Modifier.weight(1f).fillMaxWidth()) {
                    val fullPanelMaxHeight = (maxHeight - bottomBarHeight).coerceAtLeast(120.dp)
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
                                MessageBubble(message, onShowControl = { controlDetail = it })
                            }
                            if (ai.isStreaming) {
                                item(key = "streaming") {
                                    MessageBubble(
                                        message = ChatMessage(
                                            id = -1,
                                            role = "assistant",
                                            content = ai.streamingText ?: "",
                                            isOpening = false,
                                            hasControl = ai.streamingControl,
                                            controls = ai.streamingControls,
                                        ),
                                        streaming = true,
                                        onShowControl = { controlDetail = it },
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
                            if (ai.memoryBusy || ai.memoryPending || ai.memoryError != null) {
                                val memoryStatusText = when {
                                    ai.memoryError != null -> ai.memoryError
                                    ai.memoryBusy -> ai.memoryStatus ?: "正在整理记忆…"
                                    else -> {
                                        val pendingLayers =
                                            ai.memorySchedule?.unprocessedLayers ?: 0
                                        if (pendingLayers > 0) {
                                            "有 $pendingLayers 层对话待整理"
                                        } else {
                                            "有对话待整理"
                                        }
                                    }
                                }
                                Text(
                                    memoryStatusText ?: "",
                                    color = if (ai.memoryError != null) {
                                        MaterialTheme.colorScheme.error
                                    } else if (ai.memoryBusy) {
                                        MaterialTheme.colorScheme.primary
                                    } else {
                                        MaterialTheme.colorScheme.onSurfaceVariant
                                    },
                                    style = MaterialTheme.typography.labelSmall,
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .padding(horizontal = 12.dp, vertical = 4.dp)
                                        .testTag("ai-memory-status"),
                                )
                            }
                            val heartbeatFollowsManual = state.heartbeatFollowsManual()
                            MiniDeviceStatusBar(
                                controller = state.device,
                                tables = ai.deviceHudTables,
                                history = waveHistory,
                                onClick = { hudExpanded = !hudExpanded },
                                heartbeatOn = state.heartbeatOn || heartbeatFollowsManual,
                                heartbeatLevel = state.heartbeatDisplayLevel(),
                                heartbeatError = state.heartbeatError,
                                onToggleHeartbeat = { state.toggleHeartbeat() },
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
                                    PulseButton(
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
                        }
                    }

                    if (hudExpanded) {
                        FullDeviceStatusBar(
                            controller = state.device,
                            tables = ai.deviceHudTables,
                            history = waveHistory,
                            onCollapse = { hudExpanded = false },
                            onStop = { state.stopDevice() },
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
            val colors = pulseColors
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(colors.overlay)
                    .clickable { drawerOpen = false },
            )
            Surface(
                modifier = Modifier
                    .fillMaxHeight()
                    .width(300.dp)
                    .align(Alignment.CenterStart)
                    .pointerInput(Unit) { detectTapGestures { } }
                    .testTag("session-drawer-sheet"),
                shape = RoundedCornerShape(topEnd = 12.dp, bottomEnd = 12.dp),
                color = colors.surface,
                border = BorderStroke(1.dp, colors.border),
                tonalElevation = 0.dp,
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
        controlDetail?.let { message ->
            val liveControls = when {
                message.id == -1L && ai.isStreaming -> ai.streamingControls
                message.id == -1L -> ai.messages.lastOrNull { it.role == "assistant" }?.controls
                    ?: message.controls
                else -> ai.messages.firstOrNull { it.id == message.id }?.controls
                    ?: message.controls
            }
            ModalOverlay(onDismiss = { controlDetail = null }) {
                ControlDetailPanel(
                    controls = liveControls,
                    onDismiss = { controlDetail = null },
                )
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
    val colors = pulseColors
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(colors.overlay)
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
            shape = RoundedCornerShape(12.dp),
            color = colors.surface,
            border = BorderStroke(1.dp, colors.border),
            tonalElevation = 0.dp,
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
                val colors = pulseColors
                Surface(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(vertical = 4.dp)
                        .clickable { onSelect(session.id) }
                        .testTag("drawer-session-${session.id}"),
                    shape = RoundedCornerShape(8.dp),
                    color = if (selected) colors.accentSoft else colors.surface2,
                    border = BorderStroke(1.dp, if (selected) colors.accentBorder else colors.borderSoft),
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                session.name,
                                style = MaterialTheme.typography.bodyLarge,
                                color = if (selected) colors.accent else colors.fg,
                            )
                            val subtitle = listOfNotNull(
                                session.personaName.ifBlank { null },
                                session.userCardName,
                                session.worldbookName,
                            ).joinToString(" · ")
                            if (subtitle.isNotBlank()) {
                                Text(
                                    subtitle,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = colors.muted,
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
fun MessageBubble(
    message: ChatMessage,
    streaming: Boolean = false,
    onShowControl: ((ChatMessage) -> Unit)? = null,
) {
    val isUser = message.role == "user"
    val colors = pulseColors
    val bubbleColor = if (isUser) {
        colors.accent
    } else {
        colors.surface
    }
    val contentColor = if (isUser) {
        colors.onAccent
    } else {
        colors.fg
    }
    val shape = RoundedCornerShape(
        topStart = if (isUser) 20.dp else 6.dp,
        topEnd = if (isUser) 6.dp else 20.dp,
        bottomStart = 20.dp,
        bottomEnd = 20.dp,
    )
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .testTag(if (isUser) "ai-message-user" else "ai-message-assistant"),
        horizontalArrangement = if (isUser) Arrangement.End else Arrangement.Start,
    ) {
        val controlColor = colors.accent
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
                        colors.border
                    },
                )
            },
        ) {
            Box(modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp)) {
                Column {
                    if (!isUser && message.hasControl) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier
                                .padding(bottom = 4.dp)
                                .clickable(enabled = onShowControl != null) {
                                    onShowControl?.invoke(message)
                                }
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
                            if (onShowControl != null) {
                                Text(
                                    "查看 ›",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = controlColor.copy(alpha = 0.75f),
                                    modifier = Modifier.padding(start = 6.dp),
                                )
                            }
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
                            dialogueColor = if (isUser) contentColor else colors.accent,
                            actionColor = if (isUser) {
                                contentColor.copy(alpha = 0.85f)
                            } else {
                                colors.muted
                            },
                            linkColor = if (isUser) contentColor else colors.accent,
                            codeBackground = if (isUser) {
                                contentColor.copy(alpha = 0.2f)
                            } else {
                                colors.surface
                            },
                            highlightColor = if (isUser) {
                                contentColor.copy(alpha = 0.25f)
                            } else {
                                colors.accent.copy(alpha = 0.28f)
                            },
                        )
                    }
                }
            }
        }
    }
}

private fun formatControlSeconds(value: Double?): String {
    val n = value ?: return "--"
    if (!n.isFinite() || n <= 0.0) return "--"
    val rounded = kotlin.math.round(n * 10.0) / 10.0
    return if (rounded == rounded.toLong().toDouble()) rounded.toLong().toString() else rounded.toString()
}

@Composable
private fun ControlDetailPanel(controls: List<AiControlRecord>, onDismiss: () -> Unit) {
    val colors = pulseColors
    Column(
        modifier = Modifier
            .padding(16.dp)
            .heightIn(max = 520.dp)
            .verticalScroll(rememberScrollState())
            .testTag("control-detail-dialog"),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text("设备控制指令", style = MaterialTheme.typography.titleMedium)
        if (controls.isEmpty()) {
            Text(
                "这条消息没有记录具体控制参数。",
                style = MaterialTheme.typography.bodySmall,
                color = colors.muted,
            )
        } else {
            controls.forEach { record -> ControlRecordCard(record) }
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.End,
        ) {
            TextButton(
                onClick = onDismiss,
                modifier = Modifier.testTag("control-detail-close"),
            ) {
                Text("关闭")
            }
        }
    }
}

@Composable
private fun ControlRecordCard(record: AiControlRecord) {
    val colors = pulseColors
    val title: String
    val badge: String
    val desc: String
    val metrics = mutableListOf<Pair<String, String>>()
    when (record.action) {
        "vibrate" -> {
            val timed = record.seconds != null && record.seconds > 0.0
            title = "震动"
            badge = if (timed) "定时" else "持续"
            metrics += "强度" to "${record.level ?: "--"} / 100"
            metrics += "时长" to if (timed) "${formatControlSeconds(record.seconds)} 秒" else "持续"
            desc = if (timed) {
                "按该强度持续指定时长，结束后自动停止。"
            } else {
                "按该强度持续输出，直到收到下一次控制指令或手动停止。"
            }
        }
        "wave" -> {
            val total = record.steps.sumOf { if (it.seconds.isFinite() && it.seconds > 0.0) it.seconds else 0.0 }
            title = "波形序列"
            badge = if (record.loop) "循环" else "单次"
            metrics += "步数" to "${record.steps.size} 步"
            metrics += "总时长" to "${formatControlSeconds(total)} 秒"
            desc = if (record.loop) {
                "按顺序循环播放每一段，直到收到停止指令。"
            } else {
                "按顺序播放一次每一段，全部结束后自动停止。"
            }
        }
        else -> {
            title = "设备控制"
            badge = "未知"
            desc = record.error?.takeIf { it.isNotBlank() }?.let { "执行失败：$it" }
                ?: "未识别的控制指令。"
        }
    }
    Surface(
        shape = RoundedCornerShape(12.dp),
        color = colors.surface2,
        border = BorderStroke(1.dp, colors.borderSoft),
    ) {
        Column(
            modifier = Modifier.padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    title,
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.weight(1f),
                )
                Surface(
                    shape = RoundedCornerShape(999.dp),
                    color = colors.accentSoft,
                ) {
                    Text(
                        badge,
                        style = MaterialTheme.typography.labelSmall,
                        color = colors.accent,
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
                    )
                }
            }
            if (metrics.isNotEmpty()) {
                Row(horizontalArrangement = Arrangement.spacedBy(20.dp)) {
                    metrics.forEach { (label, value) ->
                        Column {
                            Text(label, style = MaterialTheme.typography.labelSmall, color = colors.muted)
                            Text(
                                value,
                                style = MaterialTheme.typography.titleSmall,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                    }
                }
            }
            Text(desc, style = MaterialTheme.typography.bodySmall, color = colors.muted)
            if (record.action == "wave" && record.steps.isNotEmpty()) {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    record.steps.forEachIndexed { index, step ->
                        val strength = step.strength.coerceIn(0.0, 100.0)
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Text(
                                "${index + 1}",
                                style = MaterialTheme.typography.labelSmall,
                                color = colors.muted,
                                modifier = Modifier.width(14.dp),
                            )
                            Box(
                                modifier = Modifier
                                    .weight(1f)
                                    .height(6.dp)
                                    .clip(RoundedCornerShape(999.dp))
                                    .background(colors.track),
                            ) {
                                Box(
                                    modifier = Modifier
                                        .fillMaxWidth((strength / 100.0).toFloat())
                                        .fillMaxHeight()
                                        .background(colors.accent),
                                )
                            }
                            Text(
                                "强度 ${strength.roundToInt()}% · ${formatControlSeconds(step.seconds)} 秒",
                                style = MaterialTheme.typography.labelSmall,
                                color = colors.fg,
                            )
                        }
                    }
                }
            }
        }
    }
}
