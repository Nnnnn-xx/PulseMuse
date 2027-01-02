//! PulseMuse 可复用 Rust 核心：AI 对话、记忆表、提示词、工具层、模型客户端、
//! 会话、人设卡/主角卡/世界书与配置。不依赖 Tauri、Windows API 或桌面窗口。

uniffi::setup_scaffolding!();

#[cfg(target_os = "android")]
pub mod android_tls;
pub mod afterkiss;
pub mod ai;
pub mod assist;
pub mod cards;
pub mod config;
pub mod context;
pub mod control;
pub mod device;
pub mod events;
pub mod ffi;
pub mod ffi_control;
pub mod mcp;
pub mod memory;
pub mod model_client;
pub mod platform;
pub mod prompts;
pub mod secrets;
pub mod service;
pub mod sessions;
pub mod settings;
pub mod sound;
pub mod sync;
pub mod tfrock;
pub mod tools;
pub mod util;
pub mod wave;
