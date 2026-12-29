package com.pulsemuse.android.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import com.pulsemuse.core.AppTheme

private val LightColors = lightColorScheme(
    primary = Color(0xFF5B4B8A),
    secondary = Color(0xFF7A6C9E),
)

private val DarkColors = darkColorScheme(
    primary = Color(0xFFC9B8FF),
    secondary = Color(0xFFB5A8D8),
)

fun resolveDarkTheme(theme: AppTheme, systemDark: Boolean): Boolean = when (theme) {
    AppTheme.LIGHT -> false
    AppTheme.DARK -> true
    AppTheme.SYSTEM -> systemDark
}

@Composable
fun PulseMuseTheme(theme: AppTheme, content: @Composable () -> Unit) {
    val dark = resolveDarkTheme(theme, isSystemInDarkTheme())
    MaterialTheme(
        colorScheme = if (dark) DarkColors else LightColors,
        content = content,
    )
}
