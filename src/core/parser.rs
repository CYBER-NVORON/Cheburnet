use crate::core::types::Profile;
use crate::core::wireguard::WireGuardParser;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as BASE64_URL;
use base64::Engine;
use std::collections::HashMap;
use url::Url;

pub struct LinkParser;

impl LinkParser {
    pub fn parse(input: &str) -> Option<Profile> {
        let trimmed = input.trim();
        let profile = if trimmed.starts_with("vless://") {
            Self::parse_vless(trimmed)
        } else if trimmed.starts_with("vmess://") {
            Self::parse_vmess(trimmed)
        } else if trimmed.starts_with("trojan://") {
            Self::parse_trojan(trimmed)
        } else if trimmed.starts_with("ss://") {
            Self::parse_shadowsocks(trimmed)
        } else if trimmed.starts_with("hysteria2://") || trimmed.starts_with("hy2://") {
            Self::parse_hysteria2(trimmed)
        } else if trimmed.contains("[Interface]") && trimmed.contains("[Peer]") {
            WireGuardParser::parse_conf(trimmed, "WireGuard")
        } else {
            None
        };
        profile.filter(|p| !p.host.trim().is_empty() && p.port > 0)
    }

    pub fn parse_vless(link: &str) -> Option<Profile> {
        let url = Url::parse(link).ok()?;
        let uuid = url.username().to_string();
        let host = url.host_str()?.trim_matches(['[', ']']).to_string();
        let port = url.port().unwrap_or(443);
        let name = url
            .fragment()
            .map(urlencoding_decode)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| host.clone());

        let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
        let raw_net = query
            .get("type")
            .cloned()
            .unwrap_or_else(|| "tcp".to_string());
        let network = if raw_net == "splithttp" {
            "xhttp".to_string()
        } else {
            raw_net
        };
        let security = query.get("security").cloned().unwrap_or_default();
        let flow = query.get("flow").cloned().unwrap_or_default();
        let sni = query.get("sni").cloned().unwrap_or_else(|| host.clone());
        let fp = query
            .get("fp")
            .cloned()
            .unwrap_or_else(|| "chrome".to_string());
        let pbk = query.get("pbk").cloned().unwrap_or_default();
        let sid = query.get("sid").cloned().unwrap_or_default();
        let spx = query.get("spx").cloned().unwrap_or_default();
        let path = query.get("path").cloned().unwrap_or_default();
        let host_hdr = query.get("host").cloned().unwrap_or_default();
        let mode = query
            .get("mode")
            .cloned()
            .unwrap_or_else(|| "auto".to_string());
        let service_name = query.get("serviceName").cloned().unwrap_or_default();
        let alpn: Vec<String> = query
            .get("alpn")
            .map(|a| {
                a.split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        let mut user = serde_json::json!({
            "id": uuid,
            "encryption": query.get("encryption").cloned().unwrap_or_else(|| "none".to_string())
        });
        if !flow.is_empty() && network == "tcp" {
            user["flow"] = serde_json::json!(flow);
        }

        let mut stream_settings = serde_json::json!({
            "network": if network.is_empty() { "tcp" } else { &network }
        });

        match network.as_str() {
            "xhttp" => {
                let mut xhttp = serde_json::json!({ "mode": mode });
                if !path.is_empty() {
                    xhttp["path"] = serde_json::json!(path);
                }
                if !host_hdr.is_empty() {
                    xhttp["host"] = serde_json::json!(host_hdr);
                }
                if let Some(extra_raw) = query.get("extra") {
                    if let Ok(extra_val) = serde_json::from_str::<serde_json::Value>(extra_raw) {
                        xhttp["extra"] = extra_val;
                    }
                }
                if let Some(pad) = query.get("x_padding_bytes") {
                    xhttp["xPaddingBytes"] = serde_json::json!(pad);
                }
                stream_settings["xhttpSettings"] = xhttp;
            }
            "ws" => {
                let mut ws = serde_json::json!({});
                if !path.is_empty() {
                    ws["path"] = serde_json::json!(path);
                }
                if !host_hdr.is_empty() {
                    ws["headers"] = serde_json::json!({ "Host": host_hdr });
                }
                stream_settings["wsSettings"] = ws;
            }
            "grpc" => {
                let mut grpc = serde_json::json!({});
                if !service_name.is_empty() {
                    grpc["serviceName"] = serde_json::json!(service_name);
                }
                stream_settings["grpcSettings"] = grpc;
            }
            "httpupgrade" => {
                let mut hu = serde_json::json!({});
                if !path.is_empty() {
                    hu["path"] = serde_json::json!(path);
                }
                if !host_hdr.is_empty() {
                    hu["host"] = serde_json::json!(host_hdr);
                }
                stream_settings["httpupgradeSettings"] = hu;
            }
            _ => {}
        }

        if security == "reality" {
            stream_settings["security"] = serde_json::json!("reality");
            stream_settings["realitySettings"] = serde_json::json!({
                "show": false,
                "fingerprint": fp,
                "serverName": sni,
                "publicKey": pbk,
                "shortId": sid,
                "spiderX": spx
            });
        } else if security == "tls" {
            stream_settings["security"] = serde_json::json!("tls");
            let mut tls_set = serde_json::json!({
                "serverName": sni,
                "fingerprint": fp
            });
            if !alpn.is_empty() {
                tls_set["alpn"] = serde_json::json!(alpn);
            }
            stream_settings["tlsSettings"] = tls_set;
        } else {
            stream_settings["security"] = serde_json::json!("none");
        }

        let outbound = serde_json::json!({
            "tag": "proxy",
            "protocol": "vless",
            "settings": {
                "vnext": [{
                    "address": host,
                    "port": port,
                    "users": [user]
                }]
            },
            "streamSettings": stream_settings
        });

        let id = format!("{:x}", md5_simple(link));
        Some(Profile {
            id,
            name,
            protocol: "vless".to_string(),
            host,
            port,
            country: String::new(),
            source: "manual".to_string(),
            raw: link.to_string(),
            outbound,
            latency_ms: None,
            favorite: false,
            custom_routing: None,
        })
    }

    pub fn parse_vmess(link: &str) -> Option<Profile> {
        let b64_part = link.strip_prefix("vmess://")?;
        let decoded_bytes = decode_base64_flexible(b64_part)?;
        let json_val: serde_json::Value = serde_json::from_slice(&decoded_bytes).ok()?;

        let host = json_val["add"].as_str()?.to_string();
        let port = match &json_val["port"] {
            serde_json::Value::Number(n) => u16::try_from(n.as_u64()?).ok()?,
            serde_json::Value::String(s) => s.parse().ok()?,
            _ => 443,
        };
        let uuid = json_val["id"].as_str()?.to_string();
        let aid = json_val["aid"].as_u64().unwrap_or(0);
        let net = json_val["net"].as_str().unwrap_or("tcp");
        let tls = json_val["tls"].as_str().unwrap_or("");
        let sni = json_val["sni"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(&host);
        let path = json_val["path"].as_str().unwrap_or("");
        let host_hdr = json_val["host"].as_str().unwrap_or("");
        let name = json_val["ps"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&host)
            .to_string();

        let mut stream_settings = serde_json::json!({
            "network": net,
            "security": if tls == "tls" { "tls" } else { "none" }
        });
        if net == "ws" {
            let mut ws = serde_json::json!({});
            if !path.is_empty() {
                ws["path"] = serde_json::json!(path);
            }
            if !host_hdr.is_empty() {
                ws["headers"] = serde_json::json!({ "Host": host_hdr });
            }
            stream_settings["wsSettings"] = ws;
        } else if net == "grpc" && !path.is_empty() {
            stream_settings["grpcSettings"] = serde_json::json!({ "serviceName": path });
        }
        if tls == "tls" {
            stream_settings["tlsSettings"] = serde_json::json!({
                "serverName": sni
            });
        }

        let outbound = serde_json::json!({
            "tag": "proxy",
            "protocol": "vmess",
            "settings": {
                "vnext": [{
                    "address": host,
                    "port": port,
                    "users": [{
                        "id": uuid,
                        "alterId": aid,
                        "security": json_val["scy"].as_str().unwrap_or("auto")
                    }]
                }]
            },
            "streamSettings": stream_settings
        });

        let id = format!("{:x}", md5_simple(link));
        Some(Profile {
            id,
            name,
            protocol: "vmess".to_string(),
            host,
            port,
            country: String::new(),
            source: "manual".to_string(),
            raw: link.to_string(),
            outbound,
            latency_ms: None,
            favorite: false,
            custom_routing: None,
        })
    }

    pub fn parse_trojan(link: &str) -> Option<Profile> {
        let url = Url::parse(link).ok()?;
        let password = urlencoding_decode(url.username());
        let host = url.host_str()?.trim_matches(['[', ']']).to_string();
        let port = url.port().unwrap_or(443);
        let name = url
            .fragment()
            .map(urlencoding_decode)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| host.clone());
        let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
        let sni = query.get("sni").cloned().unwrap_or_else(|| host.clone());
        let network = query
            .get("type")
            .cloned()
            .unwrap_or_else(|| "tcp".to_string());
        let fp = query
            .get("fp")
            .cloned()
            .unwrap_or_else(|| "chrome".to_string());

        let mut stream_settings = serde_json::json!({
            "network": network,
            "security": "tls",
            "tlsSettings": {
                "serverName": sni,
                "fingerprint": fp
            }
        });
        if network == "ws" {
            let mut ws = serde_json::json!({});
            if let Some(p) = query.get("path") {
                ws["path"] = serde_json::json!(p);
            }
            if let Some(h) = query.get("host") {
                ws["headers"] = serde_json::json!({ "Host": h });
            }
            stream_settings["wsSettings"] = ws;
        } else if network == "grpc" {
            if let Some(sn) = query.get("serviceName") {
                stream_settings["grpcSettings"] = serde_json::json!({ "serviceName": sn });
            }
        }

        let outbound = serde_json::json!({
            "tag": "proxy",
            "protocol": "trojan",
            "settings": {
                "servers": [{
                    "address": host,
                    "port": port,
                    "password": password
                }]
            },
            "streamSettings": stream_settings
        });

        let id = format!("{:x}", md5_simple(link));
        Some(Profile {
            id,
            name,
            protocol: "trojan".to_string(),
            host,
            port,
            country: String::new(),
            source: "manual".to_string(),
            raw: link.to_string(),
            outbound,
            latency_ms: None,
            favorite: false,
            custom_routing: None,
        })
    }

    pub fn parse_shadowsocks(link: &str) -> Option<Profile> {
        let body = link.strip_prefix("ss://")?;
        let (encoded, fragment) = body.split_once('#').unwrap_or((body, ""));
        if !encoded.contains('@') {
            let decoded = String::from_utf8(decode_base64_flexible(encoded)?).ok()?;
            let (credentials, endpoint) = decoded.rsplit_once('@')?;
            let (method, password) = credentials.split_once(':')?;
            let mut normalized = Url::parse(&format!("ss://{}", endpoint)).ok()?;
            normalized.set_username(method).ok()?;
            normalized.set_password(Some(password)).ok()?;
            normalized.set_fragment(Some(fragment));
            return Self::parse_shadowsocks(normalized.as_str());
        }
        let url = Url::parse(link).ok()?;
        let host = url.host_str()?.trim_matches(['[', ']']).to_string();
        let port = url.port().unwrap_or(8388);
        let name = url
            .fragment()
            .map(urlencoding_decode)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| host.clone());

        let user_info = match url.password() {
            Some(password) => format!(
                "{}:{}",
                urlencoding_decode(url.username()),
                urlencoding_decode(password)
            ),
            None => urlencoding_decode(url.username()),
        };
        let (method, password) = if user_info.contains(':') {
            let parts: Vec<&str> = user_info.splitn(2, ':').collect();
            (parts[0].to_string(), parts[1].to_string())
        } else {
            let decoded = decode_base64_flexible(&user_info)?;
            let s = String::from_utf8(decoded).ok()?;
            let parts: Vec<&str> = s.splitn(2, ':').collect();
            if parts.len() != 2 {
                return None;
            }
            (parts[0].to_string(), parts[1].to_string())
        };

        let outbound = serde_json::json!({
            "tag": "proxy",
            "protocol": "shadowsocks",
            "settings": {
                "servers": [{
                    "address": host,
                    "port": port,
                    "method": method,
                    "password": password
                }]
            }
        });

        let id = format!("{:x}", md5_simple(link));
        Some(Profile {
            id,
            name,
            protocol: "shadowsocks".to_string(),
            host,
            port,
            country: String::new(),
            source: "manual".to_string(),
            raw: link.to_string(),
            outbound,
            latency_ms: None,
            favorite: false,
            custom_routing: None,
        })
    }

    pub fn parse_hysteria2(link: &str) -> Option<Profile> {
        let url = Url::parse(link).ok()?;
        let host = url.host_str()?.trim_matches(['[', ']']).to_string();
        let port = url.port().unwrap_or(443);
        let auth = match url.password() {
            Some(password) => format!(
                "{}:{}",
                urlencoding_decode(url.username()),
                urlencoding_decode(password)
            ),
            None => urlencoding_decode(url.username()),
        };
        let name = url
            .fragment()
            .map(urlencoding_decode)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| host.clone());
        let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
        let sni = query.get("sni").cloned().unwrap_or_else(|| host.clone());
        let insecure = query
            .get("insecure")
            .map(|v| v == "1" || v == "true")
            .unwrap_or(false);
        let alpn: Vec<String> = query
            .get("alpn")
            .map(|a| {
                a.split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_else(|| vec!["h3".to_string()]);

        let mut stream_settings = serde_json::json!({
            "network": "hysteria",
            "hysteriaSettings": {
                "version": 2,
                "auth": auth
            },
            "security": "tls",
            "tlsSettings": {
                "serverName": sni,
                "allowInsecure": insecure,
                "alpn": alpn
            }
        });

        // Salamander obfuscation support for Xray 26.x
        if let Some(obfs) = query.get("obfs") {
            if obfs == "salamander" {
                if let Some(obfs_pw) = query.get("obfs-password") {
                    stream_settings["finalmask"] = serde_json::json!({
                        "udp": [{
                            "type": "salamander",
                            "settings": {
                                "password": obfs_pw
                            }
                        }]
                    });
                }
            }
        }

        let outbound = serde_json::json!({
            "tag": "proxy",
            "protocol": "hysteria",
            "settings": {
                "version": 2,
                "address": host,
                "port": port
            },
            "streamSettings": stream_settings
        });

        let id = format!("{:x}", md5_simple(link));
        Some(Profile {
            id,
            name,
            protocol: "hysteria2".to_string(),
            host,
            port,
            country: String::new(),
            source: "manual".to_string(),
            raw: link.to_string(),
            outbound,
            latency_ms: None,
            favorite: false,
            custom_routing: None,
        })
    }
}

fn urlencoding_decode(input: &str) -> String {
    let mut decoded = Vec::with_capacity(input.len());
    let mut bytes = input.as_bytes().iter().copied().peekable();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let mut lookahead = bytes.clone();
            if let (Some(hi), Some(lo)) = (lookahead.next(), lookahead.next()) {
                if let (Some(hi), Some(lo)) = ((hi as char).to_digit(16), (lo as char).to_digit(16))
                {
                    decoded.push((hi * 16 + lo) as u8);
                    bytes = lookahead;
                    continue;
                }
            }
        }
        decoded.push(byte);
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn decode_base64_flexible(input: &str) -> Option<Vec<u8>> {
    let mut s = input.trim().replace(['\n', '\r', ' '], "");
    if let Ok(data) = BASE64.decode(&s) {
        return Some(data);
    }
    if let Ok(data) = BASE64_URL.decode(&s) {
        return Some(data);
    }
    while s.len() % 4 != 0 {
        s.push('=');
    }
    BASE64.decode(&s).or_else(|_| BASE64_URL.decode(&s)).ok()
}

fn md5_simple(input: &str) -> u64 {
    let mut hash: u64 = 5381;
    for b in input.bytes() {
        hash = ((hash << 5).wrapping_add(hash)).wrapping_add(b as u64);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_text_keeps_plus_ampersand_and_utf8() {
        let p = LinkParser::parse(
            "trojan://p%2Ba%26ss@host.example:443#%D0%A2%D0%B5%D1%81%D1%82+EU&US",
        )
        .unwrap();
        assert_eq!(p.name, "Тест+EU&US");
        assert_eq!(p.outbound["settings"]["servers"][0]["password"], "p+a&ss");
    }

    #[test]
    fn shadowsocks_and_hysteria_keep_user_password_credentials() {
        let ss =
            LinkParser::parse("ss://aes-256-gcm:secret%3Apassword@host.example:8388#SS").unwrap();
        assert_eq!(
            ss.outbound["settings"]["servers"][0]["password"],
            "secret:password"
        );
        let hy = LinkParser::parse("hy2://user:secret%2Bpass@host.example:443?sni=test.example#HY")
            .unwrap();
        assert_eq!(
            hy.outbound["streamSettings"]["hysteriaSettings"]["auth"],
            "user:secret+pass"
        );
    }

    #[test]
    fn vmess_rejects_out_of_range_port() {
        let payload = BASE64.encode(br#"{"add":"host.example","id":"test","port":70000}"#);
        assert!(LinkParser::parse(&format!("vmess://{}", payload)).is_none());
    }

    #[test]
    fn imports_legacy_shadowsocks_and_ipv6_addresses() {
        let encoded = BASE64.encode("aes-256-gcm:secret:pass@[2001:db8::1]:8388");
        let profile = LinkParser::parse(&format!("ss://{}#Legacy", encoded)).unwrap();
        assert_eq!(profile.host, "2001:db8::1");
        assert_eq!(
            profile.outbound["settings"]["servers"][0]["password"],
            "secret:pass"
        );
        assert_eq!(profile.name, "Legacy");
    }
}
