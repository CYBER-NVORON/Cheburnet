//! Run explicitly with CHEBURNET_TEST_XRAY pointing to a local Windows xray.exe.
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use cheburnet::core::{
    config::ConfigManager,
    logger::AppLogger,
    ping::Pinger,
    types::{Profile, Settings},
    xray_config::XrayConfigBuilder,
    xray_service::XrayService,
};

#[test]
#[ignore = "Requires a local Windows Xray binary; no VPN credentials or network changes"]
fn xray_starts_routes_local_http_and_cleans_up() {
    let binary = std::path::PathBuf::from(
        std::env::var("CHEBURNET_TEST_XRAY").expect("Set CHEBURNET_TEST_XRAY"),
    );
    let home = std::env::temp_dir().join(format!("cheburnet-runtime-{}", uuid::Uuid::new_v4()));
    std::env::set_var("CHEBURNET_HOME", &home);
    let mut settings = Settings::default();
    settings.vpn.tun_mode = false;
    settings.routing.enabled = false;
    let profile = Profile {
        id: "local-smoke".into(),
        name: "Local smoke".into(),
        protocol: "freedom".into(),
        host: "127.0.0.1".into(),
        port: 80,
        country: String::new(),
        source: "manual".into(),
        raw: String::new(),
        outbound: serde_json::json!({"protocol":"freedom"}),
        latency_ms: None,
        favorite: false,
        custom_routing: None,
    };
    let occupied = TcpListener::bind(("127.0.0.1", 10818)).ok();
    let server = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let server_port = server.local_addr().unwrap().port();
    let http = std::thread::spawn(move || {
        let (mut stream, _) = server.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut request = [0; 2048];
        let _ = stream.read(&mut request);
        stream
            .write_all(b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .unwrap();
    });
    let service = XrayService::new(AppLogger::new());
    for pass in 0..2 {
        let built = XrayConfigBuilder::build(&profile, &settings, Some(&binary), false).unwrap();
        if occupied.is_some() {
            assert_ne!(built.socks_port, 10818);
        }
        service
            .start(&binary, &built.path, built.asset_dir.as_deref())
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        while TcpStream::connect(("127.0.0.1", built.http_port)).is_err() {
            assert!(service.is_running(), "Xray exited before opening its port");
            assert!(Instant::now() < deadline, "Xray startup timed out");
            std::thread::sleep(Duration::from_millis(30));
        }
        if pass == 0 {
            assert!(Pinger::check_service(
                &format!("http://127.0.0.1:{server_port}/smoke"),
                Some(built.http_port)
            )
            .is_some());
        }
        service.stop();
        assert!(!service.is_running());
        assert!(TcpListener::bind(("127.0.0.1", built.http_port)).is_ok());
        assert!(!ConfigManager::generated_dir().join("xray.pid").exists());
    }
    http.join().unwrap();
    drop(occupied);
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
#[ignore = "Uses real saved VPN profiles; requires CHEBURNET_TEST_DATA and CHEBURNET_TEST_XRAY"]
fn saved_profiles_reach_https_without_changing_system_proxy() {
    let source = std::path::PathBuf::from(
        std::env::var("CHEBURNET_TEST_DATA").expect("Set CHEBURNET_TEST_DATA"),
    );
    let binary = std::path::PathBuf::from(
        std::env::var("CHEBURNET_TEST_XRAY").expect("Set CHEBURNET_TEST_XRAY"),
    );
    let mut settings: Settings =
        serde_json::from_slice(&std::fs::read(source.join("settings.json")).unwrap()).unwrap();
    let value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(source.join("profiles.json")).unwrap()).unwrap();
    let profiles: Vec<Profile> =
        serde_json::from_value(value.get("profiles").cloned().unwrap_or(value)).unwrap();
    let selected = profiles
        .iter()
        .find(|p| p.id == settings.selected_profile_id)
        .expect("No selected profile");
    let mut checks = vec![selected];
    if let Some(hysteria) = profiles
        .iter()
        .find(|p| p.protocol == "hysteria2" && p.id != selected.id)
    {
        checks.push(hysteria);
    }
    let home = std::env::temp_dir().join(format!("cheburnet-live-{}", uuid::Uuid::new_v4()));
    std::env::set_var("CHEBURNET_HOME", &home);
    settings.vpn.tun_mode = false;
    settings.vpn.kill_switch = false;
    let service = XrayService::new(AppLogger::new());
    struct Cleanup(XrayService, std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            self.0.stop();
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }
    let _cleanup = Cleanup(service.clone(), home);
    for profile in checks {
        let built = XrayConfigBuilder::build(profile, &settings, Some(&binary), false).unwrap();
        service
            .start(&binary, &built.path, built.asset_dir.as_deref())
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        while TcpStream::connect(("127.0.0.1", built.http_port)).is_err() {
            assert!(
                service.is_running(),
                "Core exited during startup ({})",
                profile.protocol
            );
            assert!(Instant::now() < deadline, "Core startup timed out");
            std::thread::sleep(Duration::from_millis(30));
        }
        assert!(
            Pinger::fetch_external_ip(Some(built.http_port)).is_some(),
            "HTTPS through saved {} profile failed",
            profile.protocol
        );
        assert!(service.is_running(), "Core exited while forwarding HTTPS");
        service.stop();
        println!("HTTPS through {}: OK", profile.protocol);
    }
}
