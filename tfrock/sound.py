"""系统声音（WASAPI loopback）采集 → 震动强度映射。

后台线程读取系统默认扬声器的回环输出，按敏感度映射为 0..50 的震动强度。
只负责音频侧；BLE 写入由调用方负责。
"""

from __future__ import annotations

import math
import threading
from typing import Optional

import numpy as np

from .protocol import MAX_LEVEL, MIN_LEVEL

SAMPLE_RATE = 48000
CHUNK_FRAMES = 2400  # 50 ms
DB_FLOOR = -50.0  # 敏感度 50 时，-50 dB 以下为 0 强度
DB_CEIL = 0.0  # 0 dBFS 对应满强度 50
DB_PER_SENSITIVITY = 0.4  # 敏感度 0..100 → -20..+20 dB
ATTACK = 0.6
RELEASE = 0.25


def level_from_rms(rms: float, sensitivity: float) -> int:
    """系统音频 RMS（浮点采样，约 0..1）→ 震动强度 0..50。

    sensitivity 0..100：越大，同样的声音映射出的强度越高（小声也震）；
    越小，需要越大的声音才能产生同等强度。
    """
    if rms <= 0.0:
        return MIN_LEVEL
    db = 20.0 * math.log10(rms) + (sensitivity - 50.0) * DB_PER_SENSITIVITY
    if db <= DB_FLOOR:
        return MIN_LEVEL
    if db >= DB_CEIL:
        return MAX_LEVEL
    return round((db - DB_FLOOR) / (DB_CEIL - DB_FLOOR) * MAX_LEVEL)


class SoundMonitor:
    """读取系统回环音频，输出平滑后的强度（level）与原始音量信息。"""

    def __init__(self, device_name: Optional[str] = None) -> None:
        self.device_name = device_name
        self._lock = threading.Lock()
        self._sensitivity = 50.0
        self._level = MIN_LEVEL
        self._rms = 0.0
        self._db = -120.0
        self._smoothed = 0.0
        self._device = ""
        self._error: Optional[str] = None
        self._stop = threading.Event()
        self._thread: Optional[threading.Thread] = None

    @property
    def sensitivity(self) -> float:
        with self._lock:
            return self._sensitivity

    @sensitivity.setter
    def sensitivity(self, value: float) -> None:
        value = max(0.0, min(100.0, float(value)))
        with self._lock:
            self._sensitivity = value

    def snapshot(self) -> dict:
        with self._lock:
            return {
                "level": self._level,
                "rms": self._rms,
                "db": self._db,
                "device": self._device,
                "error": self._error,
                "running": self._thread is not None and self._thread.is_alive(),
            }

    def start(self) -> None:
        t = self._thread
        if t is not None and t.is_alive():
            return
        self._stop.clear()
        with self._lock:
            self._error = None
            self._level = MIN_LEVEL
            self._rms = 0.0
            self._db = -120.0
            self._smoothed = 0.0
        self._thread = threading.Thread(
            target=self._run, name="tfrock-sound", daemon=True
        )
        self._thread.start()

    def stop(self) -> None:
        self._stop.set()
        t = self._thread
        if t is not None and t.is_alive() and t is not threading.current_thread():
            t.join(timeout=2.0)
        self._thread = None
        with self._lock:
            self._level = MIN_LEVEL
            self._rms = 0.0
            self._db = -120.0
            self._smoothed = 0.0

    def _run(self) -> None:
        try:
            import soundcard as sc

            if self.device_name:
                speaker = next(
                    (s for s in sc.all_speakers() if s.name == self.device_name), None
                )
                if speaker is None:
                    raise RuntimeError(f"未找到指定扬声器：{self.device_name}")
            else:
                speaker = sc.default_speaker()
            if speaker is None:
                raise RuntimeError("没有可用的默认扬声器")
            mic = sc.get_microphone(id=str(speaker.name), include_loopback=True)
            with self._lock:
                self._device = speaker.name
            with mic.recorder(
                samplerate=SAMPLE_RATE, blocksize=CHUNK_FRAMES
            ) as rec:
                while not self._stop.is_set():
                    data = rec.record(numframes=CHUNK_FRAMES)
                    if self._stop.is_set():
                        break
                    self._update(self._calc_rms(data))
        except Exception as e:
            with self._lock:
                self._error = f"系统音频采集失败：{e}"
                self._level = MIN_LEVEL

    @staticmethod
    def _calc_rms(data) -> float:
        samples = np.asarray(data, dtype=np.float64)
        if samples.size == 0:
            return 0.0
        return float(np.sqrt(np.mean(samples * samples)))

    def _update(self, rms: float) -> None:
        db = 20.0 * math.log10(max(rms, 1e-6))
        with self._lock:
            raw = level_from_rms(rms, self._sensitivity)
            if raw >= self._smoothed:
                smoothed = ATTACK * raw + (1.0 - ATTACK) * self._smoothed
            else:
                smoothed = RELEASE * raw + (1.0 - RELEASE) * self._smoothed
            if raw == MIN_LEVEL and smoothed < 0.7:
                smoothed = 0.0
            self._smoothed = smoothed
            self._level = int(round(smoothed))
            self._rms = rms
            self._db = db
