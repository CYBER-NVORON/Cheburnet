use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::core::config::ConfigManager;
use crate::core::parser::LinkParser;
use crate::core::subscription::SubscriptionManager;
use crate::core::system::is_admin;
use crate::core::types::{HappRouting, PerAppMode, Profile, ProfileRoutingMode, Settings};
use crate::core::zapret_service::ZapretService;

pub const YOUTUBE_DISCORD_DOMAINS: &[&str] = &[
    "domain:googlevideo.com",
    "domain:youtube.com",
    "domain:youtu.be",
    "domain:ytimg.com",
    "domain:ggpht.com",
    "domain:gvt1.com",
    "domain:youtube-nocookie.com",
    "domain:discord.com",
    "domain:discordapp.com",
    "domain:discordapp.net",
    "domain:discord.gg",
    "domain:discord.media",
    "domain:discord-attachments-uploads-prd.storage.googleapis.com",
    "domain:dis.gd",
];

pub struct BuiltConfig {
    pub path: PathBuf,
    pub asset_dir: Option<PathBuf>,
    pub uses_tun: bool,
    pub socks_port: u16,
    pub http_port: u16,
}

pub struct XrayConfigBuilder;

impl XrayConfigBuilder {
    pub fn build(
        profile: &Profile,
        settings: &Settings,
        xray_binary: Option<&Path>,
        zapret_active: bool,
    ) -> Result<BuiltConfig, Box<dyn std::error::Error + Send + Sync>> {
        let base_asset_dir = xray_binary
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());

        let custom_r = profile.custom_routing.as_ref().filter(|r| r.enabled);
        let use_global = match custom_r.map(|r| &r.mode) {
            Some(ProfileRoutingMode::NoRouting) | Some(ProfileRoutingMode::CustomOnly) => false,
            _ => true,
        };

        // Check if active subscription provides Happ routing & custom geoip/geosite
        let active_sub = settings
            .subscriptions
            .iter()
            .find(|s| s.name == profile.source);
        let happ_routing: Option<&HappRouting> =
            if use_global && settings.routing.enabled && settings.routing.use_subscription_rules {
                active_sub.and_then(|s| s.happ_routing.as_ref())
            } else {
                None
            };

        let sub_asset_dir = active_sub.map(|s| SubscriptionManager::sub_geo_dir(&s.id));
        let effective_asset_dir = match (&sub_asset_dir, &base_asset_dir) {
            (Some(sd), _)
                if sd.join("geosite.dat").exists()
                    && sd.join("geoip.dat").exists()
                    && happ_routing.is_some() =>
            {
                Some(sd.clone())
            }
            _ => base_asset_dir.clone(),
        };

        let geoip_codes = effective_asset_dir
            .as_ref()
            .map(|d| extract_geodata_codes(&d.join("geoip.dat")))
            .unwrap_or_default();
        let geosite_codes = effective_asset_dir
            .as_ref()
            .map(|d| extract_geodata_codes(&d.join("geosite.dat")))
            .unwrap_or_default();

        let has_geoip = !geoip_codes.is_empty();
        let has_wintun = base_asset_dir
            .as_ref()
            .map(|d| d.join("wintun.dll").exists())
            .unwrap_or(false);
        let can_tun = settings.vpn.tun_mode && has_wintun && is_admin();

        let socks_port = crate::core::system::find_free_port(10818, &[]);
        let http_port = crate::core::system::find_free_port(10819, &[socks_port]);

        let outbounds = vec![
            Self::build_proxy_outbound(profile),
            json!({
                "tag": "direct",
                "protocol": "freedom"
            }),
            json!({
                "tag": "block",
                "protocol": "blackhole",
                "settings": {
                    "response": { "type": "none" }
                }
            }),
        ];

        let mut rules = Vec::new();

        // 0. Prevent TUN routing loop for Xray itself
        if can_tun {
            rules.push(json!({
                "type": "field",
                "process": ["xray/"],
                "outboundTag": "direct"
            }));
        }

        // 1. Private / LAN IP ranges always direct
        if has_geoip && geoip_codes.contains("PRIVATE") {
            rules.push(json!({
                "type": "field",
                "ip": ["geoip:private"],
                "outboundTag": "direct"
            }));
        } else {
            rules.push(json!({
                "type": "field",
                "ip": [
                    "10.0.0.0/8",
                    "172.16.0.0/12",
                    "192.168.0.0/16",
                    "127.0.0.0/8",
                    "169.254.0.0/16"
                ],
                "outboundTag": "direct"
            }));
        }

        // 2. Prevent routing loop to VPN server IP/domain
        if !profile.host.is_empty() {
            if profile.host.parse::<std::net::IpAddr>().is_ok() {
                rules.push(json!({
                    "type": "field",
                    "ip": [profile.host],
                    "outboundTag": "direct"
                }));
            } else {
                rules.push(json!({
                    "type": "field",
                    "domain": [format!("full:{}", profile.host)],
                    "outboundTag": "direct"
                }));
            }
        }

        // 3. Zapret Coordination: Everything handled by Zapret bypasses VPN!
        if zapret_active {
            let mut zapret_domains: Vec<String> = YOUTUBE_DISCORD_DOMAINS
                .iter()
                .map(|s| s.to_string())
                .collect();
            if !settings.zapret.install_dir.is_empty() {
                let extra =
                    ZapretService::collect_bypass_domains(Path::new(&settings.zapret.install_dir));
                for d in extra {
                    if !zapret_domains.contains(&d) {
                        zapret_domains.push(d);
                    }
                }
            }
            rules.push(json!({
                "type": "field",
                "domain": zapret_domains,
                "outboundTag": "direct"
            }));
        }

        let mut default_outbound = "proxy";

        // 4. Per-Profile Custom Routing Rules (override priority before global rules)
        if let Some(cr) = custom_r {
            if cr.mode != ProfileRoutingMode::NoRouting {
                let cr_apps: Vec<String> = cr
                    .per_app_list
                    .iter()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if !cr_apps.is_empty() {
                    let tag = match cr.per_app_mode {
                        PerAppMode::BypassVpn => "direct",
                        PerAppMode::OnlyVpn => {
                            default_outbound = "direct";
                            "proxy"
                        }
                    };
                    rules.push(json!({
                        "type": "field",
                        "process": cr_apps,
                        "outboundTag": tag
                    }));
                }

                if cr.block_ads {
                    let ad_rules = filter_domain_rules(
                        &[
                            "geosite:category-ads-all".to_string(),
                            "geosite:category-ads".to_string(),
                        ],
                        &geosite_codes,
                    );
                    if !ad_rules.is_empty() {
                        rules.push(
                            json!({ "type": "field", "domain": ad_rules, "outboundTag": "block" }),
                        );
                    }
                }

                let c_block = normalize_domain_list(&cr.block_domains, &geosite_codes);
                if !c_block.is_empty() {
                    rules.push(
                        json!({ "type": "field", "domain": c_block, "outboundTag": "block" }),
                    );
                }
                let c_proxy = normalize_domain_list(&cr.proxy_domains, &geosite_codes);
                if !c_proxy.is_empty() {
                    rules.push(
                        json!({ "type": "field", "domain": c_proxy, "outboundTag": "proxy" }),
                    );
                }
                let c_direct = normalize_domain_list(&cr.direct_domains, &geosite_codes);
                if !c_direct.is_empty() {
                    rules.push(
                        json!({ "type": "field", "domain": c_direct, "outboundTag": "direct" }),
                    );
                }
            }
        }

        // 5. Global Per-App Split Tunneling & Routing Rules
        if use_global && settings.routing.enabled {
            let per_app_clean: Vec<String> = settings
                .routing
                .per_app_list
                .iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if !per_app_clean.is_empty() {
                let tag = match settings.routing.per_app_mode {
                    PerAppMode::BypassVpn => "direct",
                    PerAppMode::OnlyVpn => {
                        default_outbound = "direct";
                        "proxy"
                    }
                };
                rules.push(json!({
                    "type": "field",
                    "process": per_app_clean,
                    "outboundTag": tag
                }));
            }

            if settings.routing.enabled {
                if settings.routing.block_ads {
                    let ad_rules = filter_domain_rules(
                        &[
                            "geosite:category-ads-all".to_string(),
                            "geosite:category-ads".to_string(),
                        ],
                        &geosite_codes,
                    );
                    if !ad_rules.is_empty() {
                        rules.push(json!({
                            "type": "field",
                            "domain": ad_rules,
                            "outboundTag": "block"
                        }));
                    }
                }

                if let Some(hr) = happ_routing {
                    if !hr.global_proxy && default_outbound == "proxy" {
                        default_outbound = "direct";
                    }

                    let apply_block = |rules: &mut Vec<serde_json::Value>| {
                        let b_dom = filter_domain_rules(&hr.block_sites, &geosite_codes);
                        if !b_dom.is_empty() {
                            rules.push(
                                json!({ "type": "field", "domain": b_dom, "outboundTag": "block" }),
                            );
                        }
                        let b_ip = filter_ip_rules(&hr.block_ip, &geoip_codes);
                        if !b_ip.is_empty() {
                            rules.push(
                                json!({ "type": "field", "ip": b_ip, "outboundTag": "block" }),
                            );
                        }
                    };
                    let apply_proxy = |rules: &mut Vec<serde_json::Value>| {
                        let p_dom = filter_domain_rules(&hr.proxy_sites, &geosite_codes);
                        if !p_dom.is_empty() {
                            rules.push(
                                json!({ "type": "field", "domain": p_dom, "outboundTag": "proxy" }),
                            );
                        }
                        let p_ip = filter_ip_rules(&hr.proxy_ip, &geoip_codes);
                        if !p_ip.is_empty() {
                            rules.push(
                                json!({ "type": "field", "ip": p_ip, "outboundTag": "proxy" }),
                            );
                        }
                    };
                    let apply_direct = |rules: &mut Vec<serde_json::Value>| {
                        let d_dom = filter_domain_rules(&hr.direct_sites, &geosite_codes);
                        if !d_dom.is_empty() {
                            rules.push(json!({ "type": "field", "domain": d_dom, "outboundTag": "direct" }));
                        }
                        let d_ip = filter_ip_rules(&hr.direct_ip, &geoip_codes);
                        if !d_ip.is_empty() {
                            rules.push(
                                json!({ "type": "field", "ip": d_ip, "outboundTag": "direct" }),
                            );
                        }
                    };

                    for step in hr.route_order.split('-') {
                        match step.trim() {
                            "block" => apply_block(&mut rules),
                            "proxy" => apply_proxy(&mut rules),
                            "direct" => apply_direct(&mut rules),
                            _ => {}
                        }
                    }
                } else {
                    let mut auto_direct = Vec::new();
                    for tag in [
                        "geosite:private",
                        "geosite:category-ru",
                        "geosite:steam",
                        "geosite:twitch",
                        "geosite:epicgames",
                        "geosite:riot",
                    ] {
                        if is_valid_geosite(tag, &geosite_codes) {
                            auto_direct.push(tag.to_string());
                        }
                    }
                    if !auto_direct.is_empty() {
                        rules.push(json!({
                            "type": "field",
                            "domain": auto_direct,
                            "outboundTag": "direct"
                        }));
                    }
                    if geoip_codes.contains("RU") {
                        rules.push(json!({
                            "type": "field",
                            "ip": ["geoip:ru"],
                            "outboundTag": "direct"
                        }));
                    }
                }

                let u_block =
                    normalize_domain_list(&settings.routing.block_domains, &geosite_codes);
                if !u_block.is_empty() {
                    rules.push(
                        json!({ "type": "field", "domain": u_block, "outboundTag": "block" }),
                    );
                }

                let u_proxy =
                    normalize_domain_list(&settings.routing.proxy_domains, &geosite_codes);
                if !u_proxy.is_empty() {
                    rules.push(
                        json!({ "type": "field", "domain": u_proxy, "outboundTag": "proxy" }),
                    );
                }

                let u_direct =
                    normalize_domain_list(&settings.routing.direct_domains, &geosite_codes);
                if !u_direct.is_empty() {
                    rules.push(
                        json!({ "type": "field", "domain": u_direct, "outboundTag": "direct" }),
                    );
                }

                let u_cidrs = filter_ip_rules(&settings.routing.direct_cidrs, &geoip_codes);
                if !u_cidrs.is_empty() {
                    rules.push(json!({ "type": "field", "ip": u_cidrs, "outboundTag": "direct" }));
                }
            }
        }

        // 6. Final fallback rule
        rules.push(
            json!({ "type": "field", "network": "tcp,udp", "outboundTag": default_outbound }),
        );

        let mut inbounds = vec![
            json!({
                "tag": "socks-in",
                "port": socks_port,
                "listen": "127.0.0.1",
                "protocol": "socks",
                "settings": { "auth": "noauth", "udp": true },
                "sniffing": {
                    "enabled": true,
                    "destOverride": ["http", "tls", "quic"]
                }
            }),
            json!({
                "tag": "http-in",
                "port": http_port,
                "listen": "127.0.0.1",
                "protocol": "http",
                "settings": { "allowTransparent": false },
                "sniffing": {
                    "enabled": true,
                    "destOverride": ["http", "tls", "quic"]
                }
            }),
        ];

        if can_tun {
            let mut tun_settings = json!({
                "name": "CheburTun",
                "mtu": 1500,
                "gateway": ["172.19.0.1/30", "fd42:6368:6562::1/126"],
                "dns": ["1.1.1.1", "8.8.8.8"],
                "autoSystemRoutingTable": ["0.0.0.0/0", "::/0"],
                "autoOutboundsInterface": "auto",
                "autoSystemDnsToGateway": true
            });
            if settings.vpn.kill_switch {
                tun_settings["autoSystemWfpBlockLeak"] = json!(["allexceptlan"]);
            } else if settings.vpn.dns_protection {
                tun_settings["autoSystemWfpBlockLeak"] = json!(["dns", "misconfigtun"]);
            }
            inbounds.push(json!({
                "tag": "tun-in",
                "port": 0,
                "protocol": "tun",
                "settings": tun_settings,
                "sniffing": {
                    "enabled": true,
                    "destOverride": ["http", "tls", "quic"]
                }
            }));
        }

        let mut dns_servers: Vec<serde_json::Value> = Vec::new();
        let mut dns_hosts: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();

        if let Some(hr) = happ_routing {
            for (k, v) in &hr.dns_hosts {
                dns_hosts.insert(k.clone(), v.clone());
            }

            // 1. Domestic DoH (for RU / direct sites -> https+local:// so domestic DNS skips VPN!)
            let domestic_addr = if hr.domestic_dns_type.eq_ignore_ascii_case("DoH")
                && !hr.domestic_dns_domain.is_empty()
            {
                if let Some(host) = extract_url_host(&hr.domestic_dns_domain) {
                    if !hr.domestic_dns_ip.is_empty() && host.parse::<std::net::IpAddr>().is_err() {
                        dns_hosts.insert(host, hr.domestic_dns_ip.clone());
                    }
                }
                to_local_doh(&hr.domestic_dns_domain)
            } else if !hr.domestic_dns.is_empty() {
                hr.domestic_dns.clone()
            } else {
                String::new()
            };

            if !domestic_addr.is_empty() {
                let mut dom_list = vec![
                    "domain:ru".to_string(),
                    "domain:рф".to_string(),
                    "domain:su".to_string(),
                ];
                for tag in [
                    "geosite:category-ru",
                    "geosite:private",
                    "geosite:whitelist",
                ] {
                    if is_valid_geosite(tag, &geosite_codes) {
                        dom_list.push(tag.to_string());
                    }
                }
                dns_servers.push(json!({
                    "address": domestic_addr,
                    "domains": dom_list
                }));
            }

            // 2. Remote DoH (encrypted DNS for everything else via VPN!)
            if hr.remote_dns_type.eq_ignore_ascii_case("DoH") && !hr.remote_dns_domain.is_empty() {
                if let Some(host) = extract_url_host(&hr.remote_dns_domain) {
                    if !hr.remote_dns_ip.is_empty() && host.parse::<std::net::IpAddr>().is_err() {
                        dns_hosts.insert(host, hr.remote_dns_ip.clone());
                    }
                }
                dns_servers.push(json!(hr.remote_dns_domain));
            } else if !hr.remote_dns.is_empty() {
                dns_servers.push(json!(hr.remote_dns));
            }
        }

        if dns_servers.is_empty() {
            if settings.vpn.dns_protection {
                let mut ru_doms = vec![
                    "domain:ru".to_string(),
                    "domain:рф".to_string(),
                    "domain:su".to_string(),
                ];
                if is_valid_geosite("geosite:category-ru", &geosite_codes) {
                    ru_doms.push("geosite:category-ru".to_string());
                }
                dns_servers.push(json!({
                    "address": "https+local://77.88.8.8/dns-query",
                    "domains": ru_doms
                }));
                dns_servers.push(json!("https://1.1.1.1/dns-query"));
                dns_servers.push(json!("https://8.8.8.8/dns-query"));
            } else {
                dns_servers = vec![json!("1.1.1.1"), json!("8.8.8.8"), json!("77.88.8.8")];
            }
        }

        // Fallback plain IP + optional localhost when not TUN
        if !settings.vpn.dns_protection {
            dns_servers.push(json!("1.1.1.1"));
            if !can_tun {
                dns_servers.push(json!("localhost"));
            }
        }

        let mut dns_obj = json!({ "servers": dns_servers });
        if !dns_hosts.is_empty() {
            dns_obj["hosts"] = json!(dns_hosts);
        }

        let domain_strategy = happ_routing
            .map(|hr| hr.domain_strategy.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("IPIfNonMatch");

        let config = json!({
            "log": { "loglevel": "warning" },
            "dns": dns_obj,
            "inbounds": inbounds,
            "outbounds": outbounds,
            "routing": {
                "domainStrategy": domain_strategy,
                "rules": rules
            }
        });

        let output_dir = ConfigManager::generated_dir();
        fs::create_dir_all(&output_dir)?;
        let output_file = output_dir.join("xray_config.json");
        let json_str = serde_json::to_string_pretty(&config)?;
        fs::write(&output_file, json_str.as_bytes())?;

        Ok(BuiltConfig {
            path: output_file,
            asset_dir: effective_asset_dir,
            uses_tun: can_tun,
            socks_port,
            http_port,
        })
    }

    pub fn build_proxy_outbound(profile: &Profile) -> serde_json::Value {
        if !profile.raw.trim().is_empty() {
            if let Some(parsed) = LinkParser::parse(&profile.raw) {
                let mut ob = parsed.outbound;
                ob["tag"] = json!("proxy");
                return ob;
            }
        }

        if let Some(proto) = profile.outbound.get("protocol") {
            if proto.is_string() {
                let mut ob = profile.outbound.clone();
                ob["tag"] = json!("proxy");
                return ob;
            }
        }

        let ob = &profile.outbound;
        let proto = profile.protocol.to_lowercase();
        let host = if !profile.host.is_empty() {
            profile.host.clone()
        } else {
            ob["server"].as_str().unwrap_or("").to_string()
        };
        let port = if profile.port > 0 {
            profile.port
        } else {
            ob["server_port"].as_u64().unwrap_or(443) as u16
        };

        if proto == "vless" {
            let uuid = ob["uuid"].as_str().unwrap_or("").to_string();
            let flow = ob["flow"].as_str().unwrap_or("").to_string();
            let mut user = json!({ "id": uuid, "encryption": "none" });
            if !flow.is_empty() {
                user["flow"] = json!(flow);
            }
            let mut stream_settings = json!({ "network": "tcp" });
            if let Some(tls) = ob.get("tls") {
                if let Some(real) = tls.get("reality") {
                    stream_settings["security"] = json!("reality");
                    stream_settings["realitySettings"] = json!({
                        "show": false,
                        "fingerprint": tls["utls"]["fingerprint"].as_str().unwrap_or("firefox"),
                        "serverName": tls["server_name"].as_str().unwrap_or(&host),
                        "publicKey": real["public_key"].as_str().unwrap_or(""),
                        "shortId": real["short_id"].as_str().unwrap_or(""),
                        "spiderX": real["spider_x"].as_str().unwrap_or("")
                    });
                } else if tls["enabled"].as_bool().unwrap_or(false) {
                    stream_settings["security"] = json!("tls");
                    stream_settings["tlsSettings"] = json!({
                        "serverName": tls["server_name"].as_str().unwrap_or(&host),
                        "fingerprint": tls["utls"]["fingerprint"].as_str().unwrap_or("chrome")
                    });
                }
            }
            json!({
                "tag": "proxy",
                "protocol": "vless",
                "settings": { "vnext": [{ "address": host, "port": port, "users": [user] }] },
                "streamSettings": stream_settings
            })
        } else {
            let mut fallback = ob.clone();
            fallback["tag"] = json!("proxy");
            if fallback.get("protocol").is_none() {
                fallback["protocol"] = json!(proto);
            }
            fallback
        }
    }
}

fn extract_url_host(url_str: &str) -> Option<String> {
    url::Url::parse(url_str.trim())
        .ok()
        .and_then(|u| u.host_str().map(|s| s.to_string()))
}

fn to_local_doh(url_str: &str) -> String {
    let t = url_str.trim();
    if let Some(rest) = t.strip_prefix("https://") {
        format!("https+local://{}", rest)
    } else {
        t.to_string()
    }
}

fn normalize_domain_list(list: &[String], geosite_codes: &HashSet<String>) -> Vec<String> {
    let mut out = Vec::new();
    for d in list {
        let s = d.trim();
        if s.is_empty() {
            continue;
        }
        if s.starts_with("geosite:") {
            if is_valid_geosite(s, geosite_codes) {
                out.push(s.to_string());
            }
        } else if s.starts_with("domain:") || s.starts_with("full:") || s.starts_with("regexp:") {
            out.push(s.to_string());
        } else if s.starts_with('.') {
            out.push(format!("domain:{}", s.trim_start_matches('.')));
        } else {
            out.push(format!("domain:{}", s));
        }
    }
    out
}

fn filter_domain_rules(list: &[String], geosite_codes: &HashSet<String>) -> Vec<String> {
    list.iter()
        .filter(|s| {
            let st = s.trim();
            !st.is_empty() && (!st.starts_with("geosite:") || is_valid_geosite(st, geosite_codes))
        })
        .cloned()
        .collect()
}

fn filter_ip_rules(list: &[String], geoip_codes: &HashSet<String>) -> Vec<String> {
    list.iter()
        .filter(|s| {
            let st = s.trim();
            if st.is_empty() {
                return false;
            }
            if let Some(code) = st.strip_prefix("geoip:") {
                let code_up = code.split('@').next().unwrap_or(code).to_uppercase();
                return geoip_codes.contains(&code_up);
            }
            true
        })
        .cloned()
        .collect()
}

fn is_valid_geosite(rule: &str, geosite_codes: &HashSet<String>) -> bool {
    if let Some(rest) = rule.strip_prefix("geosite:") {
        let code = rest.split('@').next().unwrap_or(rest).to_uppercase();
        geosite_codes.contains(&code)
    } else {
        true
    }
}

/// Cached lightweight protobuf scanner for GeoIP/GeoSite CountryCode tags.
fn extract_geodata_codes(path: &Path) -> HashSet<String> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (u64, u64, HashSet<String>)>>> = OnceLock::new();

    let Ok(meta) = fs::metadata(path) else {
        return HashSet::new();
    };
    let len = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some((c_len, c_mtime, c_set)) = cache.lock().unwrap().get(path) {
        if *c_len == len && *c_mtime == mtime {
            return c_set.clone();
        }
    }

    let mut codes = HashSet::new();
    let Ok(data) = fs::read(path) else {
        return codes;
    };
    let mut pos = 0usize;
    while pos < data.len() {
        let Some((tag, next_p)) = read_varint(&data, pos) else {
            break;
        };
        pos = next_p;
        let field_num = tag >> 3;
        let wire_type = tag & 0x7;
        if wire_type == 2 {
            let Some((len, body_start)) = read_varint(&data, pos) else {
                break;
            };
            let body_end = body_start.saturating_add(len as usize);
            if body_end > data.len() {
                break;
            }
            if field_num == 1 {
                if let Some(code) = read_nested_country_code(&data[body_start..body_end]) {
                    codes.insert(code.to_uppercase());
                }
            }
            pos = body_end;
        } else {
            pos = skip_field(&data, pos, wire_type);
        }
    }

    cache
        .lock()
        .unwrap()
        .insert(path.to_path_buf(), (len, mtime, codes.clone()));
    codes
}

fn read_nested_country_code(msg: &[u8]) -> Option<String> {
    let mut pos = 0usize;
    while pos < msg.len() {
        let (tag, next_p) = read_varint(msg, pos)?;
        pos = next_p;
        let field_num = tag >> 3;
        let wire_type = tag & 0x7;
        if wire_type == 2 {
            let (len, start) = read_varint(msg, pos)?;
            let end = start.saturating_add(len as usize);
            if end > msg.len() {
                return None;
            }
            if field_num == 1 {
                return std::str::from_utf8(&msg[start..end])
                    .ok()
                    .map(|s| s.to_string());
            }
            pos = end;
        } else {
            pos = skip_field(msg, pos, wire_type);
        }
    }
    None
}

fn read_varint(data: &[u8], mut pos: usize) -> Option<(u64, usize)> {
    let mut val = 0u64;
    let mut shift = 0u32;
    while pos < data.len() && shift < 64 {
        let b = data[pos];
        pos += 1;
        val |= ((b & 0x7f) as u64) << shift;
        if (b & 0x80) == 0 {
            return Some((val, pos));
        }
        shift += 7;
    }
    None
}

fn skip_field(data: &[u8], mut pos: usize, wire_type: u64) -> usize {
    match wire_type {
        0 => {
            while pos < data.len() && (data[pos] & 0x80) != 0 {
                pos += 1;
            }
            (pos + 1).min(data.len())
        }
        1 => (pos + 8).min(data.len()),
        2 => {
            if let Some((len, start)) = read_varint(data, pos) {
                (start + len as usize).min(data.len())
            } else {
                data.len()
            }
        }
        5 => (pos + 4).min(data.len()),
        _ => data.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::types::ProfileRouting;

    #[test]
    fn test_profile_custom_routing_modes() {
        let _environment = crate::core::config::TEST_ENV_LOCK.lock().unwrap();
        let mut settings = Settings::default();
        settings.routing.direct_domains = vec!["global-direct.ru".into()];
        let mut prof = crate::core::parser::LinkParser::parse(
            "vless://00000000-0000-0000-0000-000000000001@192.0.2.1:443?security=tls#Test",
        )
        .unwrap();

        // 1. CustomOnly ignores global-direct.ru and uses only profile's custom rules
        prof.custom_routing = Some(ProfileRouting {
            enabled: true,
            mode: ProfileRoutingMode::CustomOnly,
            block_ads: false,
            direct_domains: vec!["only-this.com".into()],
            proxy_domains: vec!["force-proxy.org".into()],
            block_domains: vec![],
            per_app_mode: PerAppMode::BypassVpn,
            per_app_list: vec!["game.exe".into()],
        });

        let tmp = std::env::temp_dir().join(format!("chebur-cfg-{}", uuid::Uuid::new_v4()));
        std::env::set_var("CHEBURNET_HOME", &tmp);
        let built = XrayConfigBuilder::build(&prof, &settings, None, false).unwrap();
        let txt = fs::read_to_string(&built.path).unwrap();
        assert!(txt.contains("domain:only-this.com"));
        assert!(txt.contains("domain:force-proxy.org"));
        assert!(txt.contains("game.exe"));
        assert!(!txt.contains("global-direct.ru"));

        // 2. MergeWithGlobal includes BOTH profile custom rules AND global-direct.ru
        prof.custom_routing.as_mut().unwrap().mode = ProfileRoutingMode::MergeWithGlobal;
        let built2 = XrayConfigBuilder::build(&prof, &settings, None, false).unwrap();
        let txt2 = fs::read_to_string(&built2.path).unwrap();
        assert!(txt2.contains("domain:only-this.com"));
        assert!(txt2.contains("domain:global-direct.ru"));

        // 3. NoRouting skips both custom domain rules and global-direct.ru
        prof.custom_routing.as_mut().unwrap().mode = ProfileRoutingMode::NoRouting;
        let built3 = XrayConfigBuilder::build(&prof, &settings, None, false).unwrap();
        let txt3 = fs::read_to_string(&built3.path).unwrap();
        assert!(!txt3.contains("domain:only-this.com"));
        assert!(!txt3.contains("domain:global-direct.ru"));

        // Disabling routing must also disable its per-app rules.
        prof.custom_routing = None;
        settings.routing.enabled = false;
        settings.routing.per_app_list = vec!["ignored.exe".into()];
        let built = XrayConfigBuilder::build(&prof, &settings, None, true).unwrap();
        let config: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&built.path).unwrap()).unwrap();
        let text = config.to_string();
        assert!(!text.contains("ignored.exe"));
        assert!(!text.contains("global-direct.ru"));
        assert!(text.contains("domain:youtube.com"));
        let dns = config["dns"]["servers"].as_array().unwrap();
        assert!(!dns.contains(&json!("1.1.1.1")));
        assert!(!dns.contains(&json!("localhost")));
        assert_ne!(built.socks_port, built.http_port);

        settings.routing.enabled = true;
        settings.routing.proxy_domains = vec!["youtube.com".into()];
        let built = XrayConfigBuilder::build(&prof, &settings, None, true).unwrap();
        let config: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&built.path).unwrap()).unwrap();
        let rules = config["routing"]["rules"].as_array().unwrap();
        let first_youtube = rules
            .iter()
            .find(|rule| {
                rule["domain"]
                    .as_array()
                    .is_some_and(|domains| domains.contains(&json!("domain:youtube.com")))
            })
            .unwrap();
        assert_eq!(first_youtube["outboundTag"], "direct");

        std::env::remove_var("CHEBURNET_HOME");
        let _ = fs::remove_dir_all(&tmp);
    }
}
