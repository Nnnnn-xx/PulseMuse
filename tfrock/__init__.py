"""tfrock —— TF-ROCK（网易春风）蓝牙震动玩具的电脑端接口。"""

from .protocol import (
    CMD_HEAT,
    CMD_LEVEL,
    CMD_MODE,
    CMD_STATE,
    MAX_LEVEL,
    MAX_MODE,
    MIN_LEVEL,
    MIN_MODE,
    DeviceError,
    RawNotification,
    Status,
    build_command,
    command_checksum,
    parse_notification,
)
from .toy import DEFAULT_NAME, Toy, ToyError
from .wave import WaveSequencer, WaveStep, parse_loop, parse_steps

__all__ = [
    "CMD_HEAT",
    "CMD_LEVEL",
    "CMD_MODE",
    "CMD_STATE",
    "MAX_LEVEL",
    "MAX_MODE",
    "MIN_LEVEL",
    "MIN_MODE",
    "DEFAULT_NAME",
    "DeviceError",
    "RawNotification",
    "Status",
    "Toy",
    "ToyError",
    "WaveSequencer",
    "WaveStep",
    "build_command",
    "command_checksum",
    "parse_loop",
    "parse_notification",
    "parse_steps",
]

__version__ = "0.1.0"
