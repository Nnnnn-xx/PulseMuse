//! WebDAV 传输接缝：生产实现使用 HTTP/WebDAV，测试使用内存假实现。

use std::future::Future;
use std::time::Duration;

use reqwest::Method;

/// 同步引擎依赖的最小 WebDAV 能力。
pub trait WebDav {
    /// 验证地址可达且凭据有效；目录不存在时尝试创建。
    fn test_connection(&self) -> Result<(), String>;
    /// 读取文件；不存在返回 `None`。
    fn get(&self, path: &str) -> Result<Option<Vec<u8>>, String>;
    /// 上传/覆盖文件。
    fn put(&self, path: &str, bytes: &[u8]) -> Result<(), String>;
    /// 创建目录；目录已存在视为成功。
    fn mkcol(&self, path: &str) -> Result<(), String>;
}

fn run<F, T>(future: F) -> Result<T, String>
where
    F: Future<Output = Result<T, String>>,
{
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("初始化 WebDAV 运行时失败：{e}"))?;
    runtime.block_on(future)
}

fn status_error(status: reqwest::StatusCode) -> String {
    match status.as_u16() {
        401 | 403 => "WebDAV 认证失败，请检查用户名和应用密码".to_string(),
        404 => "WebDAV 地址不存在".to_string(),
        code => format!("WebDAV 请求失败：HTTP {code}"),
    }
}

/// 基于 HTTP 的 WebDAV 客户端。
pub struct HttpWebDavClient {
    base_url: String,
    username: String,
    app_password: String,
    client: reqwest::Client,
}

impl HttpWebDavClient {
    pub fn new(url: &str, username: &str, app_password: &str) -> Result<Self, String> {
        let base = url.trim().trim_end_matches('/');
        if base.is_empty() {
            return Err("WebDAV 地址不能为空".to_string());
        }
        if !base.starts_with("http://") && !base.starts_with("https://") {
            return Err("WebDAV 地址需以 http:// 或 https:// 开头".to_string());
        }
        crate::model_client::ensure_tls_provider();
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| format!("初始化 WebDAV 客户端失败：{e}"))?;
        Ok(Self {
            base_url: base.to_string(),
            username: username.trim().to_string(),
            app_password: app_password.to_string(),
            client,
        })
    }

    fn url(&self, path: &str) -> String {
        if path.is_empty() {
            self.base_url.clone()
        } else {
            format!("{}/{}", self.base_url, path.trim_start_matches('/'))
        }
    }

    fn request(&self, method: Method, path: &str) -> reqwest::RequestBuilder {
        let mut builder = self.client.request(method, self.url(path));
        if !self.username.is_empty() {
            builder = builder.basic_auth(&self.username, Some(&self.app_password));
        }
        builder
    }
}

impl WebDav for HttpWebDavClient {
    fn test_connection(&self) -> Result<(), String> {
        run(async {
            let propfind = Method::from_bytes(b"PROPFIND")
                .map_err(|e| format!("WebDAV 方法无效：{e}"))?;
            let response = self
                .request(propfind, "")
                .header("Depth", "0")
                .send()
                .await
                .map_err(|e| format!("WebDAV 连接失败：{e}"))?;
            let status = response.status();
            if status.is_success() {
                return Ok(());
            }
            if status == reqwest::StatusCode::NOT_FOUND {
                let mkcol = Method::from_bytes(b"MKCOL")
                    .map_err(|e| format!("WebDAV 方法无效：{e}"))?;
                let response = self
                    .request(mkcol, "")
                    .send()
                    .await
                    .map_err(|e| format!("WebDAV 连接失败：{e}"))?;
                let status = response.status();
                if status.is_success() || status == reqwest::StatusCode::METHOD_NOT_ALLOWED {
                    return Ok(());
                }
                return Err(status_error(status));
            }
            Err(status_error(status))
        })
    }

    fn get(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        run(async {
            let response = self
                .request(Method::GET, path)
                .send()
                .await
                .map_err(|e| format!("WebDAV 请求失败：{e}"))?;
            let status = response.status();
            if status == reqwest::StatusCode::NOT_FOUND {
                return Ok(None);
            }
            if !status.is_success() {
                return Err(status_error(status));
            }
            let bytes = response
                .bytes()
                .await
                .map_err(|e| format!("读取 WebDAV 响应失败：{e}"))?;
            Ok(Some(bytes.to_vec()))
        })
    }

    fn put(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        run(async {
            let response = self
                .request(Method::PUT, path)
                .body(bytes.to_vec())
                .send()
                .await
                .map_err(|e| format!("WebDAV 上传失败：{e}"))?;
            if response.status().is_success() {
                Ok(())
            } else {
                Err(status_error(response.status()))
            }
        })
    }

    fn mkcol(&self, path: &str) -> Result<(), String> {
        run(async {
            let mkcol = Method::from_bytes(b"MKCOL")
                .map_err(|e| format!("WebDAV 方法无效：{e}"))?;
            let response = self
                .request(mkcol, path)
                .send()
                .await
                .map_err(|e| format!("WebDAV 请求失败：{e}"))?;
            let status = response.status();
            if status.is_success() || status == reqwest::StatusCode::METHOD_NOT_ALLOWED {
                Ok(())
            } else {
                Err(status_error(status))
            }
        })
    }
}
