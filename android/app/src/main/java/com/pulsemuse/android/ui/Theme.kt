package com.pulsemuse.android.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import com.pulsemuse.core.AppTheme

private val LightColors = lightColorScheme(
    primary = Color(0xFF2563EB),
    onPrimary = Color(0xFFFFFFFF),
    primaryContainer = Color(0xFFDBEAFE),
    onPrimaryContainer = Color(0xFF1E3A8A),
    secondary = Color(0xFF1D4ED8),
    onSecondary = Color(0xFFFFFFFF),
    secondaryContainer = Color(0xFFEFF6FF),
    onSecondaryContainer = Color(0xFF1E3A8A),
    tertiary = Color(0xFF0EA5E9),
    onTertiary = Color(0xFFFFFFFF),
    background = Color(0xFFF4F6FA),
    onBackground = Color(0xFF0F172A),
    surface = Color(0xFFFFFFFF),
    onSurface = Color(0xFF0F172A),
    surfaceVariant = Color(0xFFEEF2F7),
    onSurfaceVariant = Color(0xFF5B6779),
    outline = Color(0xFFCBD5E1),
    outlineVariant = Color(0xFFE2E8F0),
    error = Color(0xFFB91C1C),
    onError = Color(0xFFFFFFFF),
)

private val DarkColors = darkColorScheme(
    primary = Color(0xFF6EA8FF),
    onPrimary = Color(0xFF0B1220),
    primaryContainer = Color(0xFF1E3A8A),
    onPrimaryContainer = Color(0xFFDBEAFE),
    secondary = Color(0xFF8BB9FF),
    onSecondary = Color(0xFF0B1220),
    secondaryContainer = Color(0xFF172033),
    onSecondaryContainer = Color(0xFFDBEAFE),
    tertiary = Color(0xFF60A5FA),
    onTertiary = Color(0xFF0B1220),
    background = Color(0xFF0F1117),
    onBackground = Color(0xFFE8ECF3),
    surface = Color(0xFF171A22),
    onSurface = Color(0xFFE8ECF3),
    surfaceVariant = Color(0xFF1C2029),
    onSurfaceVariant = Color(0xFF9AA4B5),
    outline = Color(0xFF3A4250),
    outlineVariant = Color(0xFF2A2F3A),
    error = Color(0xFFF87171),
    onError = Color(0xFF0B1220),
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
