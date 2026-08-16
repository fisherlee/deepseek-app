use serde::{Deserialize, Serialize};

/// App 本地配置（存于 App 数据目录 config.json）。
/// M1 阶段只保留最小字段，后续扩展：开机自启、关窗行为等。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// 端口偏好，0 表示自动（默认 3080 起探测）
    pub port: u16,
}

impl Default for Config {
    fn default() -> Self {
        Self { port: 3080 }
    }
}
