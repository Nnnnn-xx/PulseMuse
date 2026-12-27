"""波形序列：多段「强度百分比 + 时长」，支持循环。

只做校验与时间推进（纯逻辑，无 IO、无睡眠），由调用方驱动：

    seq = WaveSequencer()
    first = seq.start(steps, loop, now)
    step, alive = seq.tick(now)   # 需要写入的新步骤或 None；alive=False 时序列结束
"""

from __future__ import annotations

import math
from dataclasses import dataclass
from typing import Iterable, Optional

from .protocol import MAX_LEVEL

STRENGTH_MIN = 0.0
STRENGTH_MAX = 100.0


@dataclass(frozen=True)
class WaveStep:
    strength: float  # 0..100（百分比）
    seconds: float  # > 0

    @property
    def level(self) -> int:
        """映射到设备强度 0..50（官方 App 的 0..100 滑块的一半）。"""
        return round(self.strength * MAX_LEVEL / STRENGTH_MAX)


def _number(value, field: str) -> float:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise ValueError(f"{field} 必须是数字")
    v = float(value)
    if not math.isfinite(v):
        raise ValueError(f"{field} 必须是有限数字")
    return v


def parse_steps(raw) -> list[WaveStep]:
    """校验并规范化步骤列表；传入单个对象（dict）时视为只有一步。"""
    if isinstance(raw, dict):
        raw = [raw]
    if not isinstance(raw, list) or not raw:
        raise ValueError('"steps" 必须是非空数组')
    steps: list[WaveStep] = []
    for i, item in enumerate(raw, 1):
        if isinstance(item, WaveStep):
            steps.append(item)
            continue
        if not isinstance(item, dict):
            raise ValueError(f"第 {i} 步必须是对象（包含 strength 和 seconds）")
        strength = _number(item.get("strength"), f"第 {i} 步的 strength")
        seconds = _number(item.get("seconds"), f"第 {i} 步的 seconds")
        if strength < STRENGTH_MIN or strength > STRENGTH_MAX:
            raise ValueError(
                f"第 {i} 步的 strength 超出范围 "
                f"{STRENGTH_MIN:g}..{STRENGTH_MAX:g}（收到 {strength:g}）"
            )
        if seconds <= 0:
            raise ValueError(f"第 {i} 步的 seconds 必须大于 0（收到 {seconds:g}）")
        steps.append(WaveStep(strength=strength, seconds=seconds))
    return steps


def parse_loop(value) -> bool:
    if not isinstance(value, bool):
        raise ValueError('"loop" 必须是 true 或 false')
    return value


class WaveSequencer:
    """推进中的波形序列；调用方用 time.monotonic() 驱动。"""

    def __init__(self) -> None:
        self.steps: list[WaveStep] = []
        self.loop = False
        self.index = -1
        self.deadline = 0.0

    @property
    def active(self) -> bool:
        return self.index >= 0

    @property
    def current(self) -> Optional[WaveStep]:
        if not self.active:
            return None
        return self.steps[self.index]

    def start(self, steps: Iterable[WaveStep], loop: bool, now: float) -> WaveStep:
        items = list(steps)
        if not items:
            raise ValueError("波形至少需要一个步骤")
        self.steps = items
        self.loop = bool(loop)
        self.index = 0
        self.deadline = now + items[0].seconds
        return items[0]

    def tick(self, now: float) -> tuple[Optional[WaveStep], bool]:
        """推进到 now。返回 (需要写入的新步骤或 None, 是否仍在播放)。

        非循环序列结束时返回 (None, False)，调用方应发送停止命令。
        """
        if not self.active:
            return None, False
        if now < self.deadline:
            return None, True
        self.index += 1
        if self.index >= len(self.steps):
            if not self.loop:
                self.stop()
                return None, False
            self.index = 0
        step = self.steps[self.index]
        self.deadline += step.seconds
        if self.deadline <= now:
            self.deadline = now + step.seconds
        return step, True

    def remaining(self, now: float) -> float:
        if not self.active:
            return 0.0
        return max(0.0, self.deadline - now)

    def stop(self) -> None:
        self.steps = []
        self.index = -1
        self.deadline = 0.0
