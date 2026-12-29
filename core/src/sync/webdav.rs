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
    /// 列出目录下的文件名（不含子目录）；目录不存在返回空列表。
    fn list(&self, path: &str) -> Result<Vec<String>, String>;
}

fn extract_hrefs(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(pos) = rest.find('<') {
        rest = &rest[pos + 1..];
        let Some(end) = rest.find('>') else {
            break;
        };
        let tag = rest[..end].trim().to_ascii_lowercase();
        if tag == "href" || tag == "d:href" {
            let after = &rest[end + 1..];
            if let Some(close) = after.find('<') {
                let value = after[..close].trim();
                if !value.is_empty() {
                    out.push(value.to_string());
                }
                rest = &after[close..];
                continue;
            }
        }
        rest = &rest[end + 1..];
    }
    out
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

fn webdav_method(name: &[u8]) -> Result<Method, String> {
    Method::from_bytes(name).map_err(|e| format!("WebDAV 方法无效：{e}"))
}

fn propfind_method() -> Result<Method, String> {
    webdav_method(b"PROPFIND")
}

fn mkcol_method() -> Result<Method, String> {
    webdav_method(b"MKCOL")
}

fn status_error(status: reqwest::StatusCode) -> String {
    match status.as_u16() {
        401 | 403 => "WebDAV 认证失败，请检查用户名和应用密码".to_string(),
        404 => "WebDAV 地址不存在".to_string(),
        code => format!("WebDAV 请求失败：HTTP {code}"),
    }
}

pub const REMOTE_FOLDER: &str = "PulseMuse";

fn scoped_base_url(url: &str) -> String {
    let base = url.trim().trim_end_matches('/');
    if base.ends_with(&format!("/{REMOTE_FOLDER}")) {
        base.to_string()
    } else {
        format!("{base}/{REMOTE_FOLDER}")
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
            base_url: scoped_base_url(base).to_string(),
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
            let propfind = propfind_method()?;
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
                let mkcol = mkcol_method()?;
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
            let mkcol = mkcol_method()?;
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

    fn list(&self, path: &str) -> Result<Vec<String>, String> {
        run(async {
            let propfind = propfind_method()?;
            let response = self
                .request(propfind, path)
                .header("Depth", "1")
                .send()
                .await
                .map_err(|e| format!("WebDAV 请求失败：{e}"))?;
            let status = response.status();
            if status == reqwest::StatusCode::NOT_FOUND {
                return Ok(Vec::new());
            }
            if !status.is_success() {
                return Err(status_error(status));
            }
            let body = response
                .text()
                .await
                .map_err(|e| format!("读取 WebDAV 目录失败：{e}"))?;
            let dir_name = path.trim_matches('/');
            let mut names = Vec::new();
            for href in extract_hrefs(&body) {
                let trimmed = href.trim_end_matches('/');
                let Some(name) = trimmed.rsplit('/').next() else {
                    continue;
                };
                if name.is_empty() || name == dir_name || !name.ends_with(".enc") {
                    continue;
                }
                if !names.iter().any(|existing| existing == name) {
                    names.push(name.to_string());
                }
            }
            Ok(names)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_base_url_under_pulsemuse_folder() {
        assert_eq!(
            scoped_base_url("https://dav.example.com/remote/"),
            "https://dav.example.com/remote/PulseMuse"
        );
        assert_eq!(
            scoped_base_url("https://dav.example.com/remote/PulseMuse/"),
            "https://dav.example.com/remote/PulseMuse"
        );
    }
}
