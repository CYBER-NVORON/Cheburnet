# Changelog

## 2.0.0

- Windows x64 client on Rust and egui, with Xray and Zapret.
- Dark interface with vector icons, animated controls, connection states and keyboard shortcuts.
- VLESS, VMess, Trojan, Shadowsocks, Hysteria2 and WireGuard profiles; subscriptions and QR import/export.
- Global and per-profile routing, Happ subscription rules and per-application split tunneling.
- Serialized connection operations, cancellation, failover, duplicate-instance protection and safe process cleanup.
- Bounded latency checks, HTTPS external IP lookup and service availability checks.
- Atomic settings saves with recovery, preserved subscription preferences and transactional engine updates.
- Restoration of previous Windows proxy settings, DNS protection and IPv6 TUN routes.
- WinINet per-connection proxy management (`INTERNET_OPTION_PER_CONNECTION_OPTION`) preserving PAC/AutoDetect flags and clearing stuck loopback proxies without requiring a valid backup file.
- Direct3D 12 WARP software renderer, smooth window drag, and window size recovery after minimize/DPI changes.
- Dynamic WFP Kill Switch (auto-cleans on exit/crash, no `netsh`), dashboard unlock control, `requireAdministrator` manifest elevation, and graceful `CTRL_BREAK_EVENT` shutdown for Xray and Zapret.
- Docker build, Rust regression tests and explicit Windows runtime checks.
