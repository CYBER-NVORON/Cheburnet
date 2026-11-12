use crate::core::types::Profile;
use serde_json::json;
use std::collections::HashMap;

pub struct WireGuardParser;

impl WireGuardParser {
    pub fn parse_conf(content: &str, name_hint: &str) -> Option<Profile> {
        let mut current_section = String::new();
        let mut interface: HashMap<String, String> = HashMap::new();
        let mut peers: Vec<HashMap<String, String>> = Vec::new();

        for raw in content.lines() {
            let line = raw.trim().trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                current_section = line[1..line.len() - 1].trim().to_lowercase();
                if current_section == "peer" {
                    peers.push(HashMap::new());
                }
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim().to_lowercase();
                let val = v.trim().to_string();
                if current_section == "interface" {
                    interface.insert(key, val);
                } else if current_section == "peer" {
                    peers.last_mut()?.insert(key, val);
                }
            }
        }

        let secret_key = interface.get("privatekey")?.clone();
        let addresses: Vec<String> = interface
            .get("address")
            .map(|s| {
                s.split(',')
                    .map(|a| a.trim().to_string())
                    .filter(|a| !a.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        if addresses.is_empty() {
            return None;
        }
        let mtu: u32 = interface
            .get("mtu")
            .and_then(|s| s.parse().ok())
            .unwrap_or(1420);

        let endpoint = peers.first()?.get("endpoint")?.clone();
        let (host, port) = split_endpoint(&endpoint)?;
        if host.is_empty() || port == 0 {
            return None;
        }
        let mut peer_settings = Vec::with_capacity(peers.len());
        for peer in peers {
            let public_key = peer.get("publickey")?.clone();
            let endpoint = peer.get("endpoint")?.clone();
            let (peer_host, peer_port) = split_endpoint(&endpoint)?;
            if peer_host.is_empty() || peer_port == 0 {
                return None;
            }
            let allowed_ips: Vec<String> = peer.get("allowedips").map(|s| {
                s.split(',')
                    .map(|a| a.trim().to_string())
                    .filter(|a| !a.is_empty())
                    .collect()
            })?;
            if allowed_ips.is_empty() {
                return None;
            }

            let mut peer_json = json!({
                "publicKey": public_key,
                "endpoint": endpoint,
                "allowedIPs": allowed_ips
            });
            if let Some(psk) = peer.get("presharedkey") {
                if !psk.is_empty() {
                    peer_json["preSharedKey"] = json!(psk);
                }
            }
            if let Some(ka) = peer
                .get("persistentkeepalive")
                .and_then(|s| s.parse::<u32>().ok())
            {
                peer_json["keepAlive"] = json!(ka);
            }
            peer_settings.push(peer_json);
        }

        let outbound = json!({
            "tag": "proxy",
            "protocol": "wireguard",
            "settings": {
                "secretKey": secret_key,
                "address": addresses,
                "peers": peer_settings,
                "mtu": mtu
            }
        });

        let id = format!("{:x}", md5_hash(content));
        Some(Profile {
            id,
            name: if name_hint.is_empty() {
                format!("WG {}", host)
            } else {
                name_hint.to_string()
            },
            protocol: "wireguard".to_string(),
            host,
            port,
            country: String::new(),
            source: "wireguard".to_string(),
            raw: content.to_string(),
            outbound,
            latency_ms: None,
            favorite: false,
            custom_routing: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wireguard_keeps_peers_separate_and_requires_allowed_ips() {
        let conf = "[Interface]\nPrivateKey = private\nAddress = 10.0.0.2/32\n[Peer]\nPublicKey = first\nEndpoint = [2001:db8::1]:51820\nAllowedIPs = 10.1.0.0/16\n[Peer]\nPublicKey = second\nEndpoint = other.example:51821\nAllowedIPs = 10.2.0.0/16";
        let profile = WireGuardParser::parse_conf(conf, "WG").unwrap();
        assert_eq!(profile.host, "2001:db8::1");
        let peers = profile.outbound["settings"]["peers"].as_array().unwrap();
        assert_eq!(peers.len(), 2);
        assert_eq!(peers[0]["publicKey"], "first");
        assert_eq!(peers[1]["publicKey"], "second");
        assert!(
            WireGuardParser::parse_conf(&conf.replace("AllowedIPs = 10.1.0.0/16\n", ""), "WG")
                .is_none()
        );
    }
}

fn split_endpoint(ep: &str) -> Option<(String, u16)> {
    if ep.starts_with('[') {
        let end = ep.find(']')?;
        let host = ep[1..end].to_string();
        let port = ep[end + 1..].strip_prefix(':')?.parse().ok()?;
        Some((host, port))
    } else {
        let (h, p) = ep.rsplit_once(':')?;
        Some((h.to_string(), p.parse().ok()?))
    }
}

fn md5_hash(s: &str) -> u64 {
    let mut h: u64 = 5381;
    for b in s.bytes() {
        h = ((h << 5).wrapping_add(h)).wrapping_add(b as u64);
    }
    h
}
