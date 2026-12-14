use std::collections::VecDeque;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use crate::core::config::ConfigManager;
use crate::core::system::find_free_port;
use crate::core::types::Profile;
use crate::core::xray_config::XrayConfigBuilder;

pub struct Pinger;

impl Pinger {
    pub fn ping(host: &str, port: u16, timeout: Duration) -> Option<u32> {
        let start = Instant::now();

        let addrs: Vec<_> = match (host.trim_matches(['[', ']']), port).to_socket_addrs() {
            Ok(iter) => iter.collect(),
            Err(_) => return None,
        };

        for addr in addrs {
            let remaining = timeout.checked_sub(start.elapsed())?;
            if TcpStream::connect_timeout(&addr, remaining).is_ok() {
                return Some(start.elapsed().as_millis() as u32);
            }
        }
        None
    }

    /// Real end-to-end URL-test through a single temporary Xray instance with 1-to-1
    /// SOCKS5 inbound -> outbound rules. Works for VLESS, Reality, XHTTP, Hysteria2, WireGuard, etc.
    pub fn ping_all_via_xray(
        xray_binary: &Path,
        profiles: &[Profile],
        on_result: impl Fn(String, Option<u32>) + Send + Sync + 'static,
    ) {
        // Bound listeners and QUIC sessions, regardless of subscription size.
        let callback = Arc::new(on_result);
        for batch in profiles.chunks(6) {
            if !Self::ping_batch(xray_binary, batch, callback.clone()) {
                // One malformed outbound must not prevent testing the other servers.
                for profile in batch {
                    if !Self::ping_batch(
                        xray_binary,
                        std::slice::from_ref(profile),
                        callback.clone(),
                    ) {
                        callback(profile.id.clone(), None);
                    }
                }
            }
        }
    }

    fn ping_batch(
        xray_binary: &Path,
        profiles: &[Profile],
        callback: Arc<impl Fn(String, Option<u32>) + Send + Sync + 'static>,
    ) -> bool {
        if profiles.is_empty() {
            return true;
        }

        let mut inbounds = Vec::with_capacity(profiles.len());
        let mut outbounds = Vec::with_capacity(profiles.len());
        let mut rules = Vec::with_capacity(profiles.len());
        let mut jobs: VecDeque<(String, u16)> = VecDeque::with_capacity(profiles.len());
        let mut used_ports: Vec<u16> = Vec::with_capacity(profiles.len());

        let mut next_pref = 10910u16;
        for (idx, p) in profiles.iter().enumerate() {
            let port = find_free_port(next_pref, &used_ports);
            used_ports.push(port);
            next_pref = port.saturating_add(1);

            let in_tag = format!("in-{}", idx);
            let out_tag = format!("out-{}", idx);

            inbounds.push(json!({
                "tag": in_tag,
                "listen": "127.0.0.1",
                "port": port,
                "protocol": "socks",
                "settings": { "auth": "noauth", "udp": true }
            }));

            let mut ob = XrayConfigBuilder::build_proxy_outbound(p);
            ob["tag"] = json!(out_tag);
            outbounds.push(ob);

            rules.push(json!({
                "type": "field",
                "inboundTag": [in_tag],
                "outboundTag": out_tag
            }));

            jobs.push_back((p.id.clone(), port));
        }

        let cfg = json!({
            "log": { "loglevel": "none" },
            "inbounds": inbounds,
            "outbounds": outbounds,
            "routing": { "rules": rules }
        });

        let out_dir = ConfigManager::generated_dir();
        let _ = fs::create_dir_all(&out_dir);
        let cfg_path = out_dir.join(format!("xray_ping_{}.json", uuid::Uuid::new_v4()));
        let Ok(cfg_str) = serde_json::to_string(&cfg) else {
            return false;
        };
        if fs::write(&cfg_path, cfg_str.as_bytes()).is_err() {
            return false;
        }

        let asset_dir = xray_binary.parent().unwrap_or(Path::new("."));
        let mut cmd = Command::new(xray_binary);
        cmd.args(["run", "-c", cfg_path.to_str().unwrap_or_default()])
            .current_dir(asset_dir)
            .env("XRAY_LOCATION_ASSET", asset_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }

        let Ok(mut child) = cmd.spawn() else {
            let _ = fs::remove_file(&cfg_path);
            return false;
        };

        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            crate::core::system::attach_kill_on_exit(child.as_raw_handle());
        }

        // Wait up to 1.2s for the first local SOCKS listener to accept connections
        if let Some((_, first_port)) = jobs.front() {
            let deadline = Instant::now() + Duration::from_millis(1200);
            while Instant::now() < deadline {
                if child.try_wait().ok().flatten().is_some() {
                    let _ = fs::remove_file(&cfg_path);
                    return false;
                }
                if TcpStream::connect_timeout(
                    &([127, 0, 0, 1], *first_port).into(),
                    Duration::from_millis(40),
                )
                .is_ok()
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(35));
            }
        }

        let queue = Arc::new(Mutex::new(jobs));
        let worker_count = 6usize.min(profiles.len()).max(1);
        let mut handles = Vec::with_capacity(worker_count);

        for _ in 0..worker_count {
            let q = Arc::clone(&queue);
            let cb = Arc::clone(&callback);
            handles.push(std::thread::spawn(move || loop {
                let job = { q.lock().unwrap().pop_front() };
                let Some((id, port)) = job else {
                    break;
                };
                let ms = url_test_via_socks(port, Duration::from_millis(4800));
                cb(id, ms);
            }));
        }

        for h in handles {
            let _ = h.join();
        }

        let _ = child.kill();
        let _ = child.wait();
        let _ = fs::remove_file(&cfg_path);
        true
    }

    pub fn fetch_external_ip(http_proxy_port: Option<u16>) -> Option<(String, String)> {
        let mut agent_builder = ureq::AgentBuilder::new().timeout(Duration::from_secs(6));
        if let Some(port) = http_proxy_port {
            if port > 0 {
                if let Ok(proxy) = ureq::Proxy::new(format!("http://127.0.0.1:{}", port)) {
                    agent_builder = agent_builder.proxy(proxy);
                }
            }
        }
        let agent = agent_builder.build();

        if let Ok(resp) = agent
            .get("https://ipwho.is/?fields=success,ip,country_code")
            .set("User-Agent", "CheburNet/2.0")
            .call()
        {
            if let Ok(text) = resp.into_string() {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                    if let Some(ip) = v["ip"]
                        .as_str()
                        .filter(|ip| ip.parse::<std::net::IpAddr>().is_ok())
                    {
                        let country = v["country_code"].as_str().unwrap_or_default().to_string();
                        return Some((ip.to_string(), country));
                    }
                }
            }
        }

        if let Ok(resp) = agent
            .get("https://api.ipify.org")
            .set("User-Agent", "CheburNet/2.0")
            .call()
        {
            if let Ok(ip) = resp.into_string() {
                let ip = ip.trim().to_string();
                if ip.parse::<std::net::IpAddr>().is_ok() {
                    return Some((ip, String::new()));
                }
            }
        }
        None
    }

    /// Checks whether a web service (YouTube, Discord, ChatGPT, or custom domain/URL)
    /// is reachable through the currently active VPN + Zapret routing stack.
    pub fn check_service(raw_url: &str, http_proxy_port: Option<u16>) -> Option<u32> {
        let trimmed = raw_url.trim();
        if trimmed.is_empty() {
            return None;
        }
        let target_url = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            trimmed.to_string()
        } else {
            format!("https://{}", trimmed)
        };

        let mut agent_builder = ureq::AgentBuilder::new().timeout(Duration::from_secs(5));
        if let Some(port) = http_proxy_port {
            if port > 0 {
                if let Ok(proxy) = ureq::Proxy::new(format!("http://127.0.0.1:{}", port)) {
                    agent_builder = agent_builder.proxy(proxy);
                }
            }
        }
        let agent = agent_builder.build();
        let start = Instant::now();

        match agent
            .get(&target_url)
            .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
            .call()
        {
            Ok(_) => Some((start.elapsed().as_millis() as u32).max(1)),
            Err(ureq::Error::Status(code, _)) if code < 500 => {
                Some((start.elapsed().as_millis() as u32).max(1))
            }
            Err(_) => None,
        }
    }
}

pub fn decode_qr_from_clipboard() -> Result<String, String> {
    let mut cb =
        arboard::Clipboard::new().map_err(|e| format!("Буфер обмена недоступен: {}", e))?;
    let img = cb
        .get_image()
        .map_err(|_| "В буфере обмена нет изображения QR-кода".to_string())?;

    let w = img.width;
    let h = img.height;
    let rgba = img.bytes.as_ref();
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return Err("Некорректное изображение в буфере".to_string());
    }

    let mut grey = Vec::with_capacity(w * h);
    for px in rgba.chunks_exact(4) {
        let luma = ((px[0] as u32 * 77 + px[1] as u32 * 150 + px[2] as u32 * 29) >> 8) as u8;
        grey.push(luma);
    }

    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| grey[y * w + x]);
    let grids = prepared.detect_grids();
    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            let trimmed = content.trim().to_string();
            if !trimmed.is_empty() {
                return Ok(trimmed);
            }
        }
    }

    Err("QR-код на изображении не найден".to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_qr_encode_decode_roundtrip() {
        let payload = "vless://00000000-0000-0000-0000-000000000001@192.0.2.1:443?security=reality#Example";
        let code = qrcode::QrCode::new(payload.as_bytes()).unwrap();
        let scale = 4usize;
        let quiet = 4usize;
        let side = (code.width() + quiet * 2) * scale;
        let mut grey = vec![255u8; side * side];
        for y in 0..code.width() {
            for x in 0..code.width() {
                if code[(x, y)] == qrcode::Color::Dark {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let px = (x + quiet) * scale + dx;
                            let py = (y + quiet) * scale + dy;
                            grey[py * side + px] = 0;
                        }
                    }
                }
            }
        }
        let mut prepared =
            rqrr::PreparedImage::prepare_from_greyscale(side, side, |x, y| grey[y * side + x]);
        let grids = prepared.detect_grids();
        assert!(!grids.is_empty());
        let (_meta, decoded) = grids[0].decode().unwrap();
        assert_eq!(decoded, payload);
    }
}

fn url_test_via_socks(socks_port: u16, timeout: Duration) -> Option<u32> {
    let addr = ([127, 0, 0, 1], socks_port).into();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(800)).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    // SOCKS5 greeting: NO AUTH
    stream.write_all(&[0x05, 0x01, 0x00]).ok()?;
    let mut greet_resp = [0u8; 2];
    stream.read_exact(&mut greet_resp).ok()?;
    if greet_resp != [0x05, 0x00] {
        return None;
    }

    // Start measuring from tunnel dial to cp.cloudflare.com:80 /generate_204
    let start = Instant::now();
    let host = b"cp.cloudflare.com";
    let mut req_buf = Vec::with_capacity(7 + host.len());
    req_buf.extend_from_slice(&[0x05, 0x01, 0x00, 0x03, host.len() as u8]);
    req_buf.extend_from_slice(host);
    req_buf.extend_from_slice(&80u16.to_be_bytes());
    stream.write_all(&req_buf).ok()?;

    let mut conn_resp = [0u8; 4];
    stream.read_exact(&mut conn_resp).ok()?;
    if conn_resp[1] != 0x00 {
        return None;
    }
    match conn_resp[3] {
        0x01 => {
            let mut skip = [0u8; 6];
            stream.read_exact(&mut skip).ok()?;
        }
        0x03 => {
            let mut len = [0u8; 1];
            stream.read_exact(&mut len).ok()?;
            let mut skip = vec![0u8; len[0] as usize + 2];
            stream.read_exact(&mut skip).ok()?;
        }
        0x04 => {
            let mut skip = [0u8; 18];
            stream.read_exact(&mut skip).ok()?;
        }
        _ => return None,
    }

    let http_req =
        b"HEAD /generate_204 HTTP/1.1\r\nHost: cp.cloudflare.com\r\nConnection: close\r\n\r\n";
    stream.write_all(http_req).ok()?;

    let mut resp_buf = [0u8; 64];
    let n = stream.read(&mut resp_buf).ok()?;
    if n == 0 {
        return None;
    }
    let head = String::from_utf8_lossy(&resp_buf[..n]);
    if head.contains(" 204") || head.contains(" 200") {
        Some((start.elapsed().as_millis() as u32).max(1))
    } else {
        None
    }
}
