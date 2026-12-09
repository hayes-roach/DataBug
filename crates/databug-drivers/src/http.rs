//! Shared HTTP plumbing for engines with REST APIs (CouchDB, InfluxDB, ClickHouse).

use databug_core::{ConnectionConfig, SslMode};
use serde_json::Value;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

/// When connecting through an SSH tunnel (`tls_server_name` set to a DNS host),
/// return that hostname so HTTP URLs and TLS SNI carry the original remote host
/// while reqwest connects to the local tunnel address.
fn sni_dns_host(cfg: &ConnectionConfig) -> Option<&str> {
    if !cfg.uri.trim().is_empty() {
        return None;
    }
    let host = cfg.host.trim();
    if host.starts_with("http://") || host.starts_with("https://") {
        return None;
    }
    cfg.tls_server_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.parse::<IpAddr>().is_err())
}

/// Reject explicit plaintext `http://` endpoints when TLS is required.
pub(crate) fn validate_tls_url(cfg: &ConnectionConfig) -> anyhow::Result<()> {
    if !cfg.ssl.requires_tls() {
        return Ok(());
    }
    let starts_http = |s: &str| s.as_bytes().get(..7).is_some_and(|p| p.eq_ignore_ascii_case(b"http://"));
    let uri = cfg.uri.trim();
    if !uri.is_empty() {
        if starts_http(uri) {
            anyhow::bail!("SSL mode {:?} requires HTTPS, refusing plaintext http:// URI", cfg.ssl);
        }
        return Ok(());
    }
    if starts_http(cfg.host.trim()) {
        anyhow::bail!("SSL mode {:?} requires HTTPS, refusing plaintext http:// host", cfg.ssl);
    }
    Ok(())
}

/// An HTTP client configured with rustls per `cfg.ssl` and `cfg.ca_cert_path`,
/// preserving the original hostname for TLS SNI when tunneled over SSH.
pub(crate) fn client(cfg: &ConnectionConfig) -> anyhow::Result<reqwest::Client> {
    validate_tls_url(cfg)?;
    let tls_cfg = crate::tls::client_config(cfg.ssl, cfg.ca_cert_path.as_deref())?;
    let mut builder = reqwest::Client::builder()
        .use_preconfigured_tls(tls_cfg)
        .connect_timeout(Duration::from_secs(10))
        .user_agent(concat!("DataBug/", env!("CARGO_PKG_VERSION")));
    if let Some(sni) = sni_dns_host(cfg) {
        let ip = cfg.host.trim().parse::<IpAddr>().unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
        builder = builder.resolve(sni, SocketAddr::new(ip, cfg.port));
    }
    Ok(builder.build()?)
}

fn host_url(cfg: &ConnectionConfig, scheme: &str) -> String {
    let host = sni_dns_host(cfg).unwrap_or_else(|| {
        let h = cfg.host.trim();
        if h.is_empty() { "localhost" } else { h }
    });
    format!("{scheme}://{host}:{}", cfg.port)
}

/// The server's base URL without a trailing slash: the URI field when set
/// (e.g. a cloud endpoint), otherwise `http(s)://host:port`.
pub(crate) fn base_url(cfg: &ConnectionConfig) -> String {
    let uri = cfg.uri.trim().trim_end_matches('/');
    if !uri.is_empty() {
        return uri.to_string();
    }
    let host = cfg.host.trim();
    if host.starts_with("http://") || host.starts_with("https://") {
        return format!("{}:{}", host.trim_end_matches('/'), cfg.port);
    }
    let scheme = if cfg.ssl.requires_tls() { "https" } else { "http" };
    host_url(cfg, scheme)
}

/// Like `base_url`, but for `SslMode::Prefer` probes HTTPS first (without
/// credentials) and falls back to HTTP if the server doesn't speak TLS.
/// Never falls back on `Require` / `VerifyCa` / `VerifyFull`.
pub(crate) async fn negotiate_base_url(client: &reqwest::Client, cfg: &ConnectionConfig) -> String {
    if cfg.ssl == SslMode::Prefer && cfg.uri.trim().is_empty() {
        let host = cfg.host.trim();
        if !host.starts_with("http://") && !host.starts_with("https://") {
            let https = host_url(cfg, "https");
            if client.head(&https).timeout(Duration::from_secs(3)).send().await.is_ok() {
                return https;
            }
            return host_url(cfg, "http");
        }
    }
    base_url(cfg)
}

/// Turn a non-2xx response into an error with the server's message.
pub(crate) async fn check(resp: reqwest::Response) -> anyhow::Result<reqwest::Response> {
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    let body = resp.text().await.unwrap_or_default();
    let msg = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| {
            let parts: Vec<String> = ["error", "reason", "message", "code"].iter().filter_map(|k| v.get(*k).and_then(|x| x.as_str()).map(str::to_string)).collect();
            if parts.is_empty() { None } else { Some(parts.join(": ")) }
        })
        .unwrap_or_else(|| body.trim().chars().take(500).collect());
    match status.as_u16() {
        401 => anyhow::bail!("Sign-in failed (401): {msg}"),
        403 => anyhow::bail!("Not allowed (403): {msg}"),
        _ => anyhow::bail!("HTTP {status}: {msg}"),
    }
}

/// Grid text for a JSON value: strings as-is, everything else as JSON.
pub(crate) fn json_text(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

pub(crate) fn json_type(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_f64() => "double",
        Value::Number(_) => "integer",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// Stream JSON objects as a result set whose columns are the union of
/// their top-level keys, in first-seen order.
#[cfg(feature = "couchdb")]
pub(crate) fn send_objects(docs: &[Value], limit: usize, sink: &crate::Sink) {
    let mut cols: Vec<(String, &'static str)> = Vec::new();
    for d in docs {
        if let Some(o) = d.as_object() {
            for (k, v) in o {
                if !cols.iter().any(|(c, _)| c == k) {
                    cols.push((k.clone(), json_type(v)));
                }
            }
        }
    }
    let scalar = cols.is_empty();
    if scalar {
        cols.push(("value".into(), "json"));
    }
    let metas = cols.iter().map(|(n, t)| databug_core::ColumnMeta::new(n.clone(), *t)).collect();
    let mut b = crate::Batcher::new(sink, metas, limit);
    for d in docs {
        for (k, _) in &cols {
            let v = if scalar { Some(d) } else { d.get(k) };
            b.cells().push(v.and_then(json_text).as_deref());
        }
        if !b.row_done() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use databug_core::DbKind;

    #[test]
    fn base_urls() {
        let mut c = ConnectionConfig::new(DbKind::CouchDb);
        c.host = "couch.example.com".into();
        assert_eq!(base_url(&c), "http://couch.example.com:5984");
        c.ssl = SslMode::Require;
        assert_eq!(base_url(&c), "https://couch.example.com:5984");
        c.ssl = SslMode::VerifyCa;
        assert_eq!(base_url(&c), "https://couch.example.com:5984");
        assert!(client(&c).is_err(), "VerifyCa without custom CA must fail");
        c.ssl = SslMode::VerifyFull;
        assert_eq!(base_url(&c), "https://couch.example.com:5984");

        // Through an SSH tunnel, base_url uses the original hostname for SNI/Host.
        let tunneled = crate::tunneled_config(&c, 55555);
        assert_eq!(base_url(&tunneled), "https://couch.example.com:55555");
        assert!(client(&tunneled).is_ok());

        c.uri = "https://cloud.example.com/".into();
        assert_eq!(base_url(&c), "https://cloud.example.com");
    }

    #[test]
    fn tls_required_rejects_plaintext_http_url() {
        for mode in [SslMode::Require, SslMode::VerifyCa, SslMode::VerifyFull] {
            let mut c = ConnectionConfig::new(DbKind::CouchDb);
            c.ssl = mode;
            c.uri = "http://couch.example.com:5984".into();
            assert!(client(&c).is_err(), "{mode:?} must reject http:// URI");

            c.uri = "HTTP://couch.example.com:5984".into();
            assert!(validate_tls_url(&c).is_err(), "{mode:?} must reject HTTP:// URI");

            c.uri.clear();
            c.host = "http://couch.example.com".into();
            assert!(client(&c).is_err(), "{mode:?} must reject http:// host");

            c.host = "https://couch.example.com".into();
            assert!(validate_tls_url(&c).is_ok(), "{mode:?} must allow https:// host");
        }

        for mode in [SslMode::Disable, SslMode::Prefer] {
            let mut c = ConnectionConfig::new(DbKind::CouchDb);
            c.ssl = mode;
            c.uri = "http://couch.example.com:5984".into();
            assert!(validate_tls_url(&c).is_ok());
        }
    }

    #[test]
    fn json_cells() {
        assert_eq!(json_text(&serde_json::json!("a")), Some("a".into()));
        assert_eq!(json_text(&serde_json::json!({"x": 1})), Some("{\"x\":1}".into()));
        assert_eq!(json_text(&Value::Null), None);
    }
}
