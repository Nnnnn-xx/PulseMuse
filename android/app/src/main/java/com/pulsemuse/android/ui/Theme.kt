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
    bg = Color(0xFF14110E),
    surface = Color(0xFF1D1915),
    surface2 = Color(0xFF26211B),
    surface3 = Color(0xFF2F2922),
    border = Color(0xFF352E26),
    borderSoft = Color(0xFF2A241D),
    borderStrong = Color(0xFF4A4034),
    fg = Color(0xFFF2E9DA),
    muted = Color(0xFFA89A86),
    accent = Color(0xFFE0A458),
    accentHover = Color(0xFFECB56E),
    accentSoft = Color(0xFFE0A458).copy(alpha = 0.14f),
    accentBorder = Color(0xFFE0A458).copy(alpha = 0.38f),
    onAccent = Color(0xFF1B140C),
    ok = Color(0xFF8FAE7E),
    warn = Color(0xFFD9A441),
    err = Color(0xFFD96A5A),
    track = Color(0xFF3A2F22),
    overlay = Color(0xFF080604).copy(alpha = 0.62f),
)

private val LightPalette = NightstandPalette(
    dark = false,
    bg = Color(0xFFF4EFE6),
    surface = Color(0xFFFBF7F0),
    surface2 = Color(0xFFEFE8DC),
    surface3 = Color(0xFFE6DDD0),
    border = Color(0xFFD8CCBA),
    borderSoft = Color(0xFFE6DCCD),
    borderStrong = Color(0xFFBFB09A),
    fg = Color(0xFF241C15),
    muted = Color(0xFF74675A),
    accent = Color(0xFF8F5A1A),
    accentHover = Color(0xFF7A4B12),
    accentSoft = Color(0xFF8F5A1A).copy(alpha = 0.10f),
    accentBorder = Color(0xFF8F5A1A).copy(alpha = 0.35f),
    onAccent = Color(0xFFFFF8EE),
    ok = Color(0xFF4F7A45),
    warn = Color(0xFF9A6A1C),
    err = Color(0xFFB3453A),
    track = Color(0xFFE2D6C4),
    overlay = Color(0xFF241C15).copy(alpha = 0.42f),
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

private val DarkColors = DarkPalette.toColorScheme(dark = true)
private val LightColors = LightPalette.toColorScheme(dark = false)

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
    extraSmall = RoundedCornerShape(6.dp),
    small = RoundedCornerShape(8.dp),
    medium = RoundedCornerShape(12.dp),
    large = RoundedCornerShape(16.dp),
    extraLarge = RoundedCornerShape(24.dp),
)

fun resolveDarkTheme(theme: AppTheme, systemDark: Boolean): Boolean = when (theme) {
    AppTheme.LIGHT -> false
    AppTheme.DARK -> true
    AppTheme.SYSTEM -> systemDark
}

@Composable
fun PulseMuseTheme(theme: AppTheme, content: @Composable () -> Unit) {
    val dark = resolveDarkTheme(theme, isSystemInDarkTheme())
    val palette = if (dark) DarkPalette else LightPalette
    CompositionLocalProvider(LocalNightstandPalette provides palette) {
        MaterialTheme(
            colorScheme = if (dark) DarkColors else LightColors,
            typography = NightstandTypography,
            shapes = NightstandShapes,
            content = content,
        )
    }
}
