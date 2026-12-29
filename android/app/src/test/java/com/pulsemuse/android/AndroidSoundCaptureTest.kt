package com.pulsemuse.android

import android.app.Activity
import com.pulsemuse.android.sound.AndroidSoundCapture
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class AndroidSoundCaptureTest {
    @Test
    fun deniedConsentReportsClearErrorWithoutStartingCapture() {
        val capture = AndroidSoundCapture(RuntimeEnvironment.getApplication()) {
            throw AssertionError("foreground service must not start without consent")
        }

        assertFalse(capture.prepare(Activity.RESULT_CANCELED, null))

        assertEquals("未授权系统音频采集", capture.lastError)
        assertFalse(capture.snapshot().running)
        assertEquals("未授权系统音频采集", capture.snapshot().error)
    }

    @Test
    fun missingConsentDataIsTreatedAsDenied() {
        val capture = AndroidSoundCapture(RuntimeEnvironment.getApplication()) {
            throw AssertionError("foreground service must not start without consent data")
        }

        assertFalse(capture.prepare(Activity.RESULT_OK, null))

        assertEquals("未授权系统音频采集", capture.lastError)
    }

    @Test
    fun startWithoutConsentFailsClearlyAndNeverFallsBackToMicrophone() {
        val capture = AndroidSoundCapture(RuntimeEnvironment.getApplication()) {}

        capture.start()

        assertNotNull(capture.lastError)
        assertTrue(capture.lastError!!.contains("请先授权系统音频采集"))
        assertFalse(capture.snapshot().running)
        assertEquals(0, capture.snapshot().level)
    }
}
