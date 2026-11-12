use base64::engine::general_purpose::STANDARD as BASE64;
use base64::engine::general_purpose::URL_SAFE as BASE64_URL_PAD;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as BASE64_URL;
use base64::Engine;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use url::Url;

use crate::core::config::ConfigManager;
use crate::core::parser::LinkParser;
use crate::core::types::{HappRouting, Profile};

pub struct SubFetchResult {
    pub title: Option<String>,
    pub profiles: Vec<Profile>,
    pub happ_routing: Option<HappRouting>,
    pub upload_bytes: u64,
    pub download_bytes: u64,
    pub total_bytes: u64,
    pub expire_ts: u64,
    pub update_interval_hours: u32,
}

pub struct SubscriptionManager;

impl SubscriptionManager {
    pub fn sub_id(url: &str) -> String {
        format!(
            "{:x}",
            url.trim().bytes().fold(5381u64, |h, b| (h << 5)
                .wrapping_add(h)
                .wrapping_add(b as u64))
        )
    }

    pub fn sub_geo_dir(sub_id: &str) -> PathBuf {
        ConfigManager::app_data_dir()
            .join("tools")
            .join("sub_geo")
            .join(sub_id)
    }

    pub fn fallback_name_from_url(url_str: &str) -> String {
        Url::parse(url_str.trim())
            .ok()
            .and_then(|u| u.host_str().map(|s| s.to_string()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Подписка".to_string())
    }

    pub fn fetch_and_parse(
        url: &str,
        preferred_name: Option<&str>,
    ) -> Result<SubFetchResult, Box<dyn std::error::Error + Send + Sync>> {
        let trimmed_url = url.trim();
        let resp = ureq::get(trimmed_url)
            .set("User-Agent", "Happ/4.6.1 (Windows NT 10.0; Win64; x64)")
            .timeout(std::time::Duration::from_secs(15))
            .call()?;

        let header_title = resp.header("Profile-Title").and_then(decode_profile_title);
        let routing_header = resp.header("Routing").map(|s| s.to_string());
        let userinfo_header = resp.header("Subscription-Userinfo").map(|s| s.to_string());
        let update_interval_hours: u32 = resp
            .header("Profile-Update-Interval")
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);

        let body = resp.into_string()?;

        let resolved_name = preferred_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .or_else(|| header_title.clone())
            .unwrap_or_else(|| Self::fallback_name_from_url(trimmed_url));

        let profiles = Self::parse_multi_content(&body, &resolved_name);
        if profiles.is_empty() {
            return Err("В ответе подписки не найдено поддерживаемых конфигураций".into());
        }

        let happ_routing = routing_header
            .as_deref()
            .and_then(parse_happ_routing_header);

        // If Happ subscription provides custom GeoIP/GeoSite URLs, cache them for Xray
        if let Some(ref hr) = happ_routing {
            let sid = Self::sub_id(trimmed_url);
            let geo_dir = Self::sub_geo_dir(&sid);
            if !hr.geoip_url.is_empty() || !hr.geosite_url.is_empty() {
                let _ = fs::create_dir_all(&geo_dir);
                let marker_file = geo_dir.join("urls.txt");
                let sig = format!("{}\n{}", hr.geoip_url, hr.geosite_url);
                let prev_sig = fs::read_to_string(&marker_file).unwrap_or_default();
                let need_geoip = !hr.geoip_url.is_empty()
                    && (!geo_dir.join("geoip.dat").exists() || prev_sig != sig);
                let need_geosite = !hr.geosite_url.is_empty()
                    && (!geo_dir.join("geosite.dat").exists() || prev_sig != sig);

                if need_geoip {
                    let _ = download_to_file(&hr.geoip_url, &geo_dir.join("geoip.dat"));
                }
                if need_geosite {
                    let _ = download_to_file(&hr.geosite_url, &geo_dir.join("geosite.dat"));
                }
                let _ = fs::write(&marker_file, sig);
            }
        }

        let (upload_bytes, download_bytes, total_bytes, expire_ts) = userinfo_header
            .as_deref()
            .map(parse_subscription_userinfo)
            .unwrap_or((0, 0, 0, 0));

        Ok(SubFetchResult {
            title: header_title.or(Some(resolved_name)),
            profiles,
            happ_routing,
            upload_bytes,
            download_bytes,
            total_bytes,
            expire_ts,
            update_interval_hours,
        })
    }

    pub fn parse_multi_content(content: &str, source_name: &str) -> Vec<Profile> {
        let mut profiles = Vec::new();
        let trimmed = content.trim();

        if let Some(decoded_str) = decode_base64_text(trimmed) {
            for line in decoded_str.lines() {
                if let Some(mut p) = LinkParser::parse(line) {
                    p.source = source_name.to_string();
                    profiles.push(p);
                }
            }
            if !profiles.is_empty() {
                let mut seen = HashSet::new();
                profiles.retain(|p| seen.insert(p.id.clone()));
                return profiles;
            }
        }

        for line in trimmed.lines() {
            let l = line.trim();
            if !l.is_empty() {
                if let Some(mut p) = LinkParser::parse(l) {
                    p.source = source_name.to_string();
                    profiles.push(p);
                }
            }
        }

        if profiles.is_empty() && trimmed.contains("proxies:") {
            if let Ok(yaml_val) = serde_yaml::from_str::<serde_json::Value>(trimmed) {
                if let Some(proxies) = yaml_val.get("proxies").and_then(|p| p.as_array()) {
                    for proxy in proxies {
                        if let Some(p) = parse_clash_proxy(proxy, source_name) {
                            profiles.push(p);
                        }
                    }
                }
            }
        }

        let mut seen = HashSet::new();
        profiles.retain(|p| seen.insert(p.id.clone()));
        profiles
    }

    pub fn preserve_preferences(previous: &[Profile], incoming: &mut [Profile]) {
        fn identity(profile: &Profile) -> String {
            if profile.raw.contains("://") {
                profile
                    .raw
                    .split('#')
                    .next()
                    .unwrap_or_default()
                    .to_string()
            } else {
                serde_json::to_string(&profile.outbound).unwrap_or_default()
            }
        }
        let old: HashMap<_, _> = previous.iter().map(|p| (identity(p), p)).collect();
        for profile in incoming {
            if let Some(previous) = old.get(&identity(profile)) {
                profile.id = previous.id.clone();
                profile.favorite = previous.favorite;
                profile.custom_routing = previous.custom_routing.clone();
                if LinkParser::parse(&previous.raw)
                    .is_some_and(|parsed| parsed.name != previous.name)
                {
                    profile.name = previous.name.clone();
                }
            }
        }
    }
}

fn download_to_file(
    url: &str,
    dest: &PathBuf,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let resp = ureq::get(url)
        .set("User-Agent", "CheburNet/2.0")
        .timeout(std::time::Duration::from_secs(45))
        .call()?;
    let mut reader = resp.into_reader();
    let mut buf = Vec::new();
    reader.read_to_end(&mut buf)?;
    if !buf.is_empty() {
        fs::write(dest, buf)?;
    }
    Ok(())
}

fn parse_subscription_userinfo(raw: &str) -> (u64, u64, u64, u64) {
    let mut upload = 0u64;
    let mut download = 0u64;
    let mut total = 0u64;
    let mut expire = 0u64;

    for part in raw.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            let val = v.trim().parse::<u64>().unwrap_or(0);
            match k.trim().to_lowercase().as_str() {
                "upload" => upload = val,
                "download" => download = val,
                "total" => total = val,
                "expire" => expire = val,
                _ => {}
            }
        }
    }
    (upload, download, total, expire)
}

fn decode_profile_title(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(b64) = t.strip_prefix("base64:") {
        if let Some(bytes) = decode_b64_any(b64) {
            if let Ok(s) = String::from_utf8(bytes) {
                let s = s.trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
    }
    Some(t.to_string())
}

fn parse_happ_routing_header(raw: &str) -> Option<HappRouting> {
    let t = raw.trim();
    let payload = if let Some(rest) = t.strip_prefix("happ://routing/onadd/") {
        rest
    } else if let Some(rest) = t.strip_prefix("happ://routing/") {
        rest
    } else {
        t
    };

    let json_str = if payload.starts_with('{') {
        payload.to_string()
    } else {
        let bytes = decode_b64_any(payload)?;
        String::from_utf8(bytes).ok()?
    };

    let v: serde_json::Value = serde_json::from_str(&json_str).ok()?;
    let global_proxy = match &v["GlobalProxy"] {
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::String(s) => s.eq_ignore_ascii_case("true"),
        _ => true,
    };

    let str_list = |key: &str| -> Vec<String> {
        v[key]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default()
    };

    let mut dns_hosts = HashMap::new();
    if let Some(obj) = v["DnsHosts"].as_object() {
        for (k, val) in obj {
            if let Some(ip) = val.as_str() {
                dns_hosts.insert(k.clone(), ip.to_string());
            }
        }
    }

    Some(HappRouting {
        name: v["Name"].as_str().unwrap_or("").to_string(),
        global_proxy,
        route_order: v["RouteOrder"]
            .as_str()
            .unwrap_or("block-proxy-direct")
            .to_string(),
        direct_sites: str_list("DirectSites"),
        direct_ip: str_list("DirectIp"),
        proxy_sites: str_list("ProxySites"),
        proxy_ip: str_list("ProxyIp"),
        block_sites: str_list("BlockSites"),
        block_ip: str_list("BlockIp"),
        geoip_url: v["Geoipurl"].as_str().unwrap_or("").to_string(),
        geosite_url: v["Geositeurl"].as_str().unwrap_or("").to_string(),
        remote_dns: v["RemoteDns"].as_str().unwrap_or("").to_string(),
        domestic_dns: v["DomesticDns"].as_str().unwrap_or("").to_string(),
        remote_dns_type: v["RemoteDNSType"].as_str().unwrap_or("").to_string(),
        remote_dns_domain: v["RemoteDNSDomain"].as_str().unwrap_or("").to_string(),
        remote_dns_ip: v["RemoteDNSIP"].as_str().unwrap_or("").to_string(),
        domestic_dns_type: v["DomesticDNSType"].as_str().unwrap_or("").to_string(),
        domestic_dns_domain: v["DomesticDNSDomain"].as_str().unwrap_or("").to_string(),
        domestic_dns_ip: v["DomesticDNSIP"].as_str().unwrap_or("").to_string(),
        domain_strategy: v["DomainStrategy"]
            .as_str()
            .unwrap_or("IPIfNonMatch")
            .to_string(),
        dns_hosts,
    })
}

fn decode_b64_any(input: &str) -> Option<Vec<u8>> {
    let mut s = input.trim().replace(['\n', '\r', ' '], "");
    if let Ok(d) = BASE64.decode(&s) {
        return Some(d);
    }
    if let Ok(d) = BASE64_URL.decode(&s) {
        return Some(d);
    }
    if let Ok(d) = BASE64_URL_PAD.decode(&s) {
        return Some(d);
    }
    while s.len() % 4 != 0 {
        s.push('=');
    }
    BASE64
        .decode(&s)
        .or_else(|_| BASE64_URL.decode(&s))
        .or_else(|_| BASE64_URL_PAD.decode(&s))
        .ok()
}

fn decode_base64_text(input: &str) -> Option<String> {
    if let Some(data) = decode_b64_any(input) {
        if let Ok(s) = String::from_utf8(data) {
            if s.contains("://") {
                return Some(s);
            }
        }
    }
    None
}

fn parse_clash_proxy(proxy: &serde_json::Value, source_name: &str) -> Option<Profile> {
    let name = proxy["name"].as_str()?.to_string();
    let proto = proxy["type"].as_str()?.to_lowercase();
    let host = proxy["server"].as_str()?.to_string();
    let port = u16::try_from(proxy["port"].as_u64()?)
        .ok()
        .filter(|p| *p > 0)?;

    let id = format!(
        "{:x}",
        serde_json::to_string(proxy)
            .ok()?
            .bytes()
            .fold(5381u64, |h, b| (h << 5)
                .wrapping_add(h)
                .wrapping_add(b as u64))
    );

    let mut ob = proxy.clone();
    ob["tag"] = serde_json::json!("proxy");

    Some(Profile {
        id,
        name,
        protocol: proto,
        host,
        port,
        country: String::new(),
        source: source_name.to_string(),
        raw: String::new(),
        outbound: ob,
        latency_ms: None,
        favorite: false,
        custom_routing: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::types::ProfileRouting;

    #[test]
    fn subscription_update_keeps_selected_id_name_favorite_and_routing() {
        let mut previous = LinkParser::parse("hy2://password@host.example:443#Original").unwrap();
        previous.name = "Мой сервер".into();
        previous.favorite = true;
        previous.custom_routing = Some(ProfileRouting {
            enabled: true,
            ..Default::default()
        });
        let mut incoming =
            vec![LinkParser::parse("hy2://password@host.example:443#RenamedByProvider").unwrap()];
        SubscriptionManager::preserve_preferences(std::slice::from_ref(&previous), &mut incoming);
        assert_eq!(incoming[0].id, previous.id);
        assert_eq!(incoming[0].name, "Мой сервер");
        assert!(incoming[0].favorite);
        assert!(incoming[0].custom_routing.as_ref().unwrap().enabled);
    }

    #[test]
    fn subscriptions_deduplicate_and_decode_headers() {
        let link = "hy2://password@host.example:443#Test";
        let content = format!("{}\n{}", link, link);
        for content in [content.clone(), BASE64.encode(content)] {
            assert_eq!(
                SubscriptionManager::parse_multi_content(&content, "Test").len(),
                1
            );
        }
        assert_eq!(
            parse_subscription_userinfo("upload=12; download=34; total=100; expire=123"),
            (12, 34, 100, 123)
        );
        let title = format!("base64:{}", BASE64.encode("Подписка"));
        assert_eq!(decode_profile_title(&title).as_deref(), Some("Подписка"));
        let routing = format!(
            "happ://routing/onadd/{}",
            BASE64.encode(r#"{"Name":"Custom","GlobalProxy":false,"DirectSites":["example.com"]}"#)
        );
        let routing = parse_happ_routing_header(&routing).unwrap();
        assert!(!routing.global_proxy);
        assert_eq!(routing.direct_sites, vec!["example.com"]);
    }

    #[test]
    fn clash_profiles_with_same_name_have_distinct_ids() {
        let content = "proxies:\n - {name: Test, type: trojan, server: a.example, port: 443, password: secret}\n - {name: Test, type: trojan, server: b.example, port: 443, password: secret}";
        let profiles = SubscriptionManager::parse_multi_content(content, "Clash");
        assert_eq!(profiles.len(), 2);
        assert_ne!(profiles[0].id, profiles[1].id);
    }
}
