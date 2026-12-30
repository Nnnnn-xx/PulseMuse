package com.pulsemuse.android.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.pulsemuse.core.AppTheme

/** Nightstand palette: every colour used by the Android UI lives here. */
@Immutable
data class NightstandPalette(
    val dark: Boolean,
    val bg: Color,
    val surface: Color,
    val surface2: Color,
    val surface3: Color,
    val border: Color,
    val borderSoft: Color,
    val borderStrong: Color,
    val fg: Color,
    val muted: Color,
    val accent: Color,
    val accentHover: Color,
    val accentSoft: Color,
    val accentBorder: Color,
    val onAccent: Color,
    val ok: Color,
    val warn: Color,
    val err: Color,
    val track: Color,
    val overlay: Color,
)

private val DarkPalette = NightstandPalette(
    dark = true,
    bg = Color(0xFF0B0A0D),
    surface = Color(0xFF141217),
    surface2 = Color(0xFF1C1920),
    surface3 = Color(0xFF26222C),
    border = Color(0xFF2B2632),
    borderSoft = Color(0xFF1F1B24),
    borderStrong = Color(0xFF443D4E),
    fg = Color(0xFFF6F2F8),
    muted = Color(0xFFA79FB0),
    accent = Color(0xFFDE7EA5),
    accentHover = Color(0xFFE996B6),
    accentSoft = Color(0xFFDE7EA5).copy(alpha = 0.16f),
    accentBorder = Color(0xFFDE7EA5).copy(alpha = 0.4f),
    onAccent = Color(0xFF1A0610),
    ok = Color(0xFF7FD1A8),
    warn = Color(0xFFF0C36A),
    err = Color(0xFFFF6B6B),
    track = Color(0xFF2C2632),
    overlay = Color(0xFF050406).copy(alpha = 0.7f),
)

private val LightPalette = NightstandPalette(
    dark = false,
    bg = Color(0xFFFFFFFF),
    surface = Color(0xFFFFFFFF),
    surface2 = Color(0xFFF6F4F7),
    surface3 = Color(0xFFECE8EF),
    border = Color(0xFFEBE6EE),
    borderSoft = Color(0xFFF2EEF4),
    borderStrong = Color(0xFFD2CAD8),
    fg = Color(0xFF151217),
    muted = Color(0xFF6F6878),
    accent = Color(0xFFC2185B),
    accentHover = Color(0xFFA8144F),
    accentSoft = Color(0xFFC2185B).copy(alpha = 0.08f),
    accentBorder = Color(0xFFC2185B).copy(alpha = 0.30f),
    onAccent = Color(0xFFFFFFFF),
    ok = Color(0xFF2E7D5B),
    warn = Color(0xFFA66A12),
    err = Color(0xFFC0392B),
    track = Color(0xFFEFE9F1),
    overlay = Color(0xFF151217).copy(alpha = 0.35f),
)

private fun Color.blendOver(base: Color, alpha: Float): Color = Color(
    red = red * alpha + base.red * (1f - alpha),
    green = green * alpha + base.green * (1f - alpha),
    blue = blue * alpha + base.blue * (1f - alpha),
    alpha = 1f,
)

private fun NightstandPalette.toColorScheme(dark: Boolean) = if (dark) {
    darkColorScheme(
        primary = accent,
        onPrimary = onAccent,
        primaryContainer = accent.blendOver(surface, 0.14f),
        onPrimaryContainer = accent,
        secondary = accent,
        onSecondary = onAccent,
        secondaryContainer = accent.blendOver(surface, 0.14f),
        onSecondaryContainer = accent,
        tertiary = accentHover,
        onTertiary = onAccent,
        background = bg,
        onBackground = fg,
        surface = surface,
        onSurface = fg,
        surfaceVariant = surface2,
        onSurfaceVariant = muted,
        surfaceTint = surface,
        surfaceContainerLowest = surface,
        surfaceContainerLow = surface,
        surfaceContainer = surface2,
        surfaceContainerHigh = surface2,
        surfaceContainerHighest = surface,
        outline = borderStrong,
        outlineVariant = border,
        error = err,
        onError = Color(0xFF1B140C),
        errorContainer = err.copy(alpha = 0.18f),
        onErrorContainer = err,
    )
} else {
    lightColorScheme(
        primary = accent,
        onPrimary = onAccent,
        primaryContainer = accent.blendOver(surface, 0.10f),
        onPrimaryContainer = accent,
        secondary = accent,
        onSecondary = onAccent,
        secondaryContainer = accent.blendOver(surface, 0.10f),
        onSecondaryContainer = accent,
        tertiary = accentHover,
        onTertiary = onAccent,
        background = bg,
        onBackground = fg,
        surface = surface,
        onSurface = fg,
        surfaceVariant = surface2,
        onSurfaceVariant = muted,
        surfaceTint = surface,
        surfaceContainerLowest = surface,
        surfaceContainerLow = surface,
        surfaceContainer = surface2,
        surfaceContainerHigh = surface2,
        surfaceContainerHighest = surface,
        outline = borderStrong,
        outlineVariant = border,
        error = err,
        onError = Color(0xFFFFF8EE),
        errorContainer = err.copy(alpha = 0.14f),
        onErrorContainer = err,
    )
}

enum class AccentChoice(val label: String, val value: String) {
    PINK("粉色", "pink"),
    BLUE("浅蓝", "blue");

    companion object {
        fun parse(raw: String?): AccentChoice = if (raw == BLUE.value) BLUE else PINK
    }
}

private val DarkBluePalette = DarkPalette.copy(
    accent = Color(0xFF6EA8FF),
    accentHover = Color(0xFF8BC0FF),
    accentSoft = Color(0xFF6EA8FF).copy(alpha = 0.14f),
    accentBorder = Color(0xFF6EA8FF).copy(alpha = 0.42f),
    onAccent = Color(0xFF0A1424),
)

private val LightBluePalette = LightPalette.copy(
    accent = Color(0xFF2563EB),
    accentHover = Color(0xFF1D4ED8),
    accentSoft = Color(0xFF2563EB).copy(alpha = 0.08f),
    accentBorder = Color(0xFF2563EB).copy(alpha = 0.30f),
    onAccent = Color(0xFFFFFFFF),
)

val LocalNightstandPalette = staticCompositionLocalOf { LightPalette }

val pulseColors: NightstandPalette
    @Composable get() = LocalNightstandPalette.current

private val Sans = FontFamily.SansSerif
private val Serif = FontFamily.Serif

private fun TextStyle.sans(weight: FontWeight? = null, size: Int? = null, line: Int? = null) =
    copy(
        fontFamily = Sans,
        fontWeight = weight ?: fontWeight,
        fontSize = size?.sp ?: fontSize,
        lineHeight = line?.sp ?: lineHeight,
    )

private fun TextStyle.serifNumber(size: Int, line: Int) = copy(
    fontFamily = Serif,
    fontWeight = FontWeight.SemiBold,
    fontSize = size.sp,
    lineHeight = line.sp,
    fontFeatureSettings = "tnum",
)

private val NightstandTypography = Typography().let { base ->
    base.copy(
        displayLarge = base.displayLarge.serifNumber(48, 52),
        displayMedium = base.displayMedium.serifNumber(40, 44),
        displaySmall = base.displaySmall.serifNumber(32, 38),
        headlineLarge = base.headlineLarge.serifNumber(40, 44),
        headlineMedium = base.headlineMedium.sans(FontWeight.SemiBold, 28, 34),
        headlineSmall = base.headlineSmall.sans(FontWeight.SemiBold, 24, 30),
        titleLarge = base.titleLarge.sans(FontWeight.SemiBold, 22, 28),
        titleMedium = base.titleMedium.sans(FontWeight.SemiBold, 16, 22),
        titleSmall = base.titleSmall.sans(FontWeight.SemiBold, 14, 20),
        bodyLarge = base.bodyLarge.sans(size = 15, line = 22),
        bodyMedium = base.bodyMedium.sans(size = 14, line = 20),
        bodySmall = base.bodySmall.sans(size = 12, line = 17),
        labelLarge = base.labelLarge.sans(FontWeight.Medium, 14, 20),
        labelMedium = base.labelMedium.sans(FontWeight.Medium, 12, 16),
        labelSmall = base.labelSmall.sans(FontWeight.Medium, 11, 14),
    )
}

private val NightstandShapes = Shapes(
    extraSmall = RoundedCornerShape(8.dp),
    small = RoundedCornerShape(12.dp),
    medium = RoundedCornerShape(20.dp),
    large = RoundedCornerShape(24.dp),
    extraLarge = RoundedCornerShape(28.dp),
)

fun resolveDarkTheme(theme: AppTheme, systemDark: Boolean): Boolean = when (theme) {
    AppTheme.LIGHT -> false
    AppTheme.DARK -> true
    AppTheme.SYSTEM -> systemDark
}

@Composable
fun PulseMuseTheme(
    theme: AppTheme,
    accent: AccentChoice = AccentChoice.PINK,
    content: @Composable () -> Unit,
) {
    val dark = resolveDarkTheme(theme, isSystemInDarkTheme())
    val palette = when {
        dark && accent == AccentChoice.BLUE -> DarkBluePalette
        dark -> DarkPalette
        accent == AccentChoice.BLUE -> LightBluePalette
        else -> LightPalette
    }
    val scheme = palette.toColorScheme(dark)
    CompositionLocalProvider(LocalNightstandPalette provides palette) {
        MaterialTheme(
            colorScheme = scheme,
            typography = NightstandTypography,
            shapes = NightstandShapes,
            content = content,
        )
    }
}
