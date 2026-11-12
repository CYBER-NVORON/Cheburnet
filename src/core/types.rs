use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum RoutingMode {
    FullVpn,
    SmartSplit,
    ZapretOnly,
}

impl Default for RoutingMode {
    fn default() -> Self {
        RoutingMode::SmartSplit
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PerAppMode {
    BypassVpn,
    OnlyVpn,
}

impl Default for PerAppMode {
    fn default() -> Self {
        PerAppMode::BypassVpn
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Connected,
    Disconnecting,
}

impl Default for ConnectionState {
    fn default() -> Self {
        ConnectionState::Disconnected
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HappRouting {
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_true")]
    pub global_proxy: bool,
    #[serde(default)]
    pub route_order: String,
    #[serde(default)]
    pub direct_sites: Vec<String>,
    #[serde(default)]
    pub direct_ip: Vec<String>,
    #[serde(default)]
    pub proxy_sites: Vec<String>,
    #[serde(default)]
    pub proxy_ip: Vec<String>,
    #[serde(default)]
    pub block_sites: Vec<String>,
    #[serde(default)]
    pub block_ip: Vec<String>,
    #[serde(default)]
    pub geoip_url: String,
    #[serde(default)]
    pub geosite_url: String,
    #[serde(default)]
    pub remote_dns: String,
    #[serde(default)]
    pub domestic_dns: String,
    #[serde(default)]
    pub remote_dns_type: String,
    #[serde(default)]
    pub remote_dns_domain: String,
    #[serde(default)]
    pub remote_dns_ip: String,
    #[serde(default)]
    pub domestic_dns_type: String,
    #[serde(default)]
    pub domestic_dns_domain: String,
    #[serde(default)]
    pub domestic_dns_ip: String,
    #[serde(default)]
    pub domain_strategy: String,
    #[serde(default)]
    pub dns_hosts: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServiceCheckTarget {
    pub name: String,
    pub url: String,
}

fn default_service_checks() -> Vec<ServiceCheckTarget> {
    vec![
        ServiceCheckTarget {
            name: "YouTube".to_string(),
            url: "https://www.youtube.com/generate_204".to_string(),
        },
        ServiceCheckTarget {
            name: "Discord".to_string(),
            url: "https://discord.com/api/v10/gateway".to_string(),
        },
        ServiceCheckTarget {
            name: "ChatGPT".to_string(),
            url: "https://chatgpt.com".to_string(),
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subscription {
    pub id: String,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub server_count: usize,
    #[serde(default)]
    pub happ_routing: Option<HappRouting>,
    #[serde(default)]
    pub upload_bytes: u64,
    #[serde(default)]
    pub download_bytes: u64,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub expire_ts: u64,
    #[serde(default)]
    pub update_interval_hours: u32,
    #[serde(default)]
    pub last_updated_ts: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProfileRoutingMode {
    MergeWithGlobal,
    CustomOnly,
    NoRouting,
}

impl Default for ProfileRoutingMode {
    fn default() -> Self {
        ProfileRoutingMode::MergeWithGlobal
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProfileRouting {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub mode: ProfileRoutingMode,
    #[serde(default)]
    pub block_ads: bool,
    #[serde(default)]
    pub direct_domains: Vec<String>,
    #[serde(default)]
    pub proxy_domains: Vec<String>,
    #[serde(default)]
    pub block_domains: Vec<String>,
    #[serde(default)]
    pub per_app_mode: PerAppMode,
    #[serde(default)]
    pub per_app_list: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub raw: String,
    #[serde(default)]
    pub outbound: serde_json::Value,
    #[serde(default)]
    pub latency_ms: Option<u32>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub custom_routing: Option<ProfileRouting>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpnSettings {
    #[serde(default)]
    pub auto_connect: bool,
    #[serde(default)]
    pub auto_failover: bool,
    #[serde(default)]
    pub kill_switch: bool,
    #[serde(default = "default_true")]
    pub dns_protection: bool,
    #[serde(default = "default_true")]
    pub tun_mode: bool,
}

impl Default for VpnSettings {
    fn default() -> Self {
        Self {
            auto_connect: false,
            auto_failover: false,
            kill_switch: false,
            dns_protection: true,
            tun_mode: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZapretSettings {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_zapret_mode")]
    pub mode: String,
    #[serde(default)]
    pub selected_script: String,
    #[serde(default)]
    pub install_dir: String,
    #[serde(default = "default_true")]
    pub autostart_with_app: bool,
    #[serde(default = "default_game_filter")]
    pub game_filter: String,
    #[serde(default)]
    pub ipset_filter: bool,
}

fn default_zapret_mode() -> String {
    "manual".to_string()
}

fn default_game_filter() -> String {
    "off".to_string()
}

impl Default for ZapretSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: "manual".to_string(),
            selected_script: String::new(),
            install_dir: String::new(),
            autostart_with_app: true,
            game_filter: "off".to_string(),
            ipset_filter: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingSettings {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub use_subscription_rules: bool,
    #[serde(default = "default_direct_domains")]
    pub direct_domains: Vec<String>,
    #[serde(default)]
    pub proxy_domains: Vec<String>,
    #[serde(default)]
    pub block_domains: Vec<String>,
    #[serde(default)]
    pub direct_cidrs: Vec<String>,
    #[serde(default)]
    pub block_ads: bool,
    #[serde(default)]
    pub per_app_mode: PerAppMode,
    #[serde(default)]
    pub per_app_list: Vec<String>,
}

fn default_direct_domains() -> Vec<String> {
    vec![
        ".ru".into(),
        ".рф".into(),
        ".su".into(),
        "vk.com".into(),
        "partner.steampowered.com".into(),
        "partner.steamgames.com".into(),
        "store.steampowered.com".into(),
        "twitch.tv".into(),
        "kwork.ru".into(),
        "avito.ru".into(),
        "funpay.com".into(),
        ".modulbank.ru".into(),
        "gosuslugi.ru".into(),
        "sberbank.ru".into(),
        "tinkoff.ru".into(),
        "yandex.ru".into(),
        "ya.ru".into(),
    ]
}

impl Default for RoutingSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            use_subscription_rules: true,
            direct_domains: default_direct_domains(),
            proxy_domains: Vec::new(),
            block_domains: Vec::new(),
            direct_cidrs: Vec::new(),
            block_ads: false,
            per_app_mode: PerAppMode::BypassVpn,
            per_app_list: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_accent")]
    pub accent_color: String,
    #[serde(default)]
    pub compact_mode: bool,
    #[serde(default = "default_true")]
    pub animations: bool,
    #[serde(default)]
    pub start_minimized: bool,
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
    #[serde(default = "default_true")]
    pub launch_as_admin: bool,
    #[serde(default)]
    pub selected_profile_id: String,
    #[serde(default)]
    pub routing_mode: RoutingMode,
    #[serde(default)]
    pub vpn: VpnSettings,
    #[serde(default)]
    pub zapret: ZapretSettings,
    #[serde(default)]
    pub routing: RoutingSettings,
    #[serde(default)]
    pub xray_binary_path: String,
    #[serde(default)]
    pub subscriptions: Vec<Subscription>,
    #[serde(default = "default_service_checks")]
    pub service_checks: Vec<ServiceCheckTarget>,
}

fn default_theme() -> String {
    "happ_dark".to_string()
}

fn default_accent() -> String {
    "#6366F1".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            accent_color: default_accent(),
            compact_mode: false,
            animations: true,
            start_minimized: false,
            minimize_to_tray: true,
            launch_as_admin: true,
            selected_profile_id: String::new(),
            routing_mode: RoutingMode::SmartSplit,
            vpn: VpnSettings::default(),
            zapret: ZapretSettings::default(),
            routing: RoutingSettings::default(),
            xray_binary_path: String::new(),
            subscriptions: Vec::new(),
            service_checks: default_service_checks(),
        }
    }
}
