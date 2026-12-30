package com.pulsemuse.android

import com.pulsemuse.android.ui.AccentChoice
import com.pulsemuse.android.ui.resolveDarkTheme
import com.pulsemuse.core.AppTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ThemeTest {
    @Test
    fun lightAndDarkOverrideSystemSetting() {
        assertFalse(resolveDarkTheme(AppTheme.LIGHT, systemDark = true))
        assertTrue(resolveDarkTheme(AppTheme.DARK, systemDark = false))
    }

    @Test
    fun accentChoiceParsesPinkAndBlue() {
        assertEquals(AccentChoice.PINK, AccentChoice.parse(null))
        assertEquals(AccentChoice.PINK, AccentChoice.parse("pink"))
        assertEquals(AccentChoice.BLUE, AccentChoice.parse("blue"))
        assertEquals(AccentChoice.PINK, AccentChoice.parse("unknown"))
    }

    @Test
    fun systemFollowsSystemSetting() {
        assertTrue(resolveDarkTheme(AppTheme.SYSTEM, systemDark = true))
        assertFalse(resolveDarkTheme(AppTheme.SYSTEM, systemDark = false))
    }
}
