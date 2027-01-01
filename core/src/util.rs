use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::time::{SystemTime, UNIX_EPOCH};

use rand::RngCore;

pub(crate) fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

/// 生成跨设备稳定的随机同步标识（16 字节十六进制）。
pub(crate) fn new_sync_id() -> String {
    let mut bytes = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn required(value: &str, message: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        Err(message.to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UrlScheme {
    Http,
    Https,
}

/// 解析 `http://` / `https://` URL 的协议与主机名（小写，不含端口与 IPv6 方括号）。
pub fn parse_http_url(url: &str) -> Option<(UrlScheme, String)> {
    let trimmed = url.trim();
    let (scheme, rest) = if let Some(rest) = trimmed.strip_prefix("https://") {
        (UrlScheme::Https, rest)
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        (UrlScheme::Http, rest)
    } else {
        return None;
    };
    // 拒绝反斜杠：WHATWG URL 会把 `\` 当成路径分隔符，`http://evil.com\@127.0.0.1`
    // 这类地址在解析器与 reqwest 之间会产生主机不一致。
    if rest.contains('\\') {
        return None;
    }
    let authority = rest
        .split(|c| c == '/' || c == '?' || c == '#')
        .next()
        .unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(after_bracket) = host_port.strip_prefix('[') {
        after_bracket.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    let host = host.trim().to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    Some((scheme, host))
}

pub fn is_loopback_host(host: &str) -> bool {
    if host == "localhost" {
        return true;
    }
    match host.parse::<IpAddr>() {
        Ok(ip) => ip.is_loopback(),
        Err(_) => false,
    }
}

fn ip_is_private_or_loopback(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => ipv4_is_private_or_loopback(v4),
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_unique_local()
                || (v6.segments()[0] & 0xffc0) == 0xfe80
                || v6
                    .to_ipv4_mapped()
                    .map(ipv4_is_private_or_loopback)
                    .unwrap_or(false)
        }
    }
}

fn ipv4_is_private_or_loopback(v4: Ipv4Addr) -> bool {
    let octets = v4.octets();
    v4.is_loopback()
        || v4.is_private()
        || v4.is_link_local()
        || v4.is_unspecified()
        || v4.is_broadcast()
        || octets[0] == 0
        || (octets[0] == 100 && (64..=127).contains(&octets[1]))
}

/// 模型/WebDAV 地址策略：非回环地址必须使用 `https://`，仅回环允许明文 `http://`。
pub fn validate_transport_url(url: &str, label: &str) -> Result<(), String> {
    let Some((scheme, host)) = parse_http_url(url) else {
        return Err(format!("{label}需以 http:// 或 https:// 开头"));
    };
    if scheme == UrlScheme::Http && !is_loopback_host(&host) {
        return Err(format!(
            "{label}必须使用 https://（仅本机回环地址允许 http://）"
        ));
    }
    Ok(())
}

/// 模型列表抓取地址策略：本机回环地址与聊天配置一致（允许 http/https），
/// 其余地址仅允许 `https://` 并拒绝内网/链路本地地址。
/// 域名解析成功时返回需固定的 `(host, addr)`，调用方应把连接钉在该地址上，避免 DNS 重绑定。
pub fn validate_models_fetch_url(url: &str) -> Result<Option<(String, SocketAddr)>, String> {
    let Some((scheme, host)) = parse_http_url(url) else {
        return Err("供应商 Base URL 需以 https:// 开头".into());
    };
    if is_loopback_host(&host) {
        return Ok(None);
    }
    if scheme != UrlScheme::Https {
        return Err("获取模型列表仅允许 https:// 地址".into());
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        if ip_is_private_or_loopback(ip) {
            return Err("不允许请求内网或保留地址".into());
        }
        return Ok(None);
    }
    let lookup = (host.as_str(), 443u16)
        .to_socket_addrs()
        .map_err(|_| format!("无法解析主机地址：{host}"))?;
    let mut pin: Option<SocketAddr> = None;
    for addr in lookup {
        if ip_is_private_or_loopback(addr.ip()) {
            return Err("目标主机解析到内网或回环地址，已拒绝".into());
        }
        if pin.is_none() {
            pin = Some(addr);
        }
    }
    match pin {
        Some(addr) => Ok(Some((host, addr))),
        None => Err(format!("无法解析主机地址：{host}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transport_url_requires_https_except_loopback() {
        assert!(validate_transport_url("https://api.example.com/v1", "地址").is_ok());
        assert!(validate_transport_url("http://127.0.0.1:8080/v1", "地址").is_ok());
        assert!(validate_transport_url("http://localhost:11434/v1", "地址").is_ok());
        assert!(validate_transport_url("http://[::1]:8080/v1", "地址").is_ok());
        assert!(validate_transport_url("http://api.example.com/v1", "地址").is_err());
        assert!(validate_transport_url("http://192.168.1.10/v1", "地址").is_err());
        assert!(validate_transport_url("http://evil.com\\@127.0.0.1/v1", "地址").is_err());
        assert!(validate_transport_url("https://127.0.0.1\\@8.8.8.8/v1", "地址").is_err());
    }

    #[test]
    fn models_fetch_url_requires_https_and_public_host() {
        assert!(validate_models_fetch_url("https://8.8.8.8/v1").is_ok());
        assert!(validate_models_fetch_url("http://8.8.8.8/v1").is_err());
        assert!(validate_models_fetch_url("https://127.0.0.1/v1").is_ok());
        assert!(validate_models_fetch_url("http://127.0.0.1:11434/v1").is_ok());
        assert!(validate_models_fetch_url("https://localhost/v1").is_ok());
        assert!(validate_models_fetch_url("https://192.168.0.5/v1").is_err());
        assert!(validate_models_fetch_url("https://10.0.0.2/v1").is_err());
        assert!(validate_models_fetch_url("https://[::1]/v1").is_ok());
        assert!(validate_models_fetch_url("https://127.0.0.1\\@8.8.8.8/v1").is_err());
        assert!(validate_models_fetch_url("https://8.8.8.8/v1").unwrap().is_none());
        assert!(validate_models_fetch_url("http://127.0.0.1:11434/v1")
            .unwrap()
            .is_none());
    }
}
