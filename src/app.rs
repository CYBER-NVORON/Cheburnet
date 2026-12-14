use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, Margin, Pos2, Rect, Sense, Stroke, Vec2,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::core::config::ConfigManager;
use crate::core::downloader::CoreDownloader;
use crate::core::logger::{AppLogger, LogEntry, LogSource};
use crate::core::ping::Pinger;
use crate::core::proxy_system::SystemProxy;
use crate::core::subscription::{SubFetchResult, SubscriptionManager};
use crate::core::system::{
    copy_to_clipboard, disable_kill_switch_firewall, enable_kill_switch_firewall,
    get_network_bytes, is_elevation_error,
};
use crate::core::types::{ConnectionState, Profile, Settings, Subscription};
use crate::core::xray_config::XrayConfigBuilder;
use crate::core::xray_service::XrayService;
use crate::core::zapret_service::ZapretService;
use crate::ui::draw_icons::DrawIcons;
use crate::ui::theme::Theme;
use crate::ui::views::dashboard::{DashboardView, ServiceCheckState};
use crate::ui::views::logs::{LogFilter, LogsView};
use crate::ui::views::routing::{DomainListTab, RoutingView};
use crate::ui::views::servers::ServersView;
use crate::ui::views::settings::SettingsView;
use crate::ui::views::zapret::{ZapretListTab, ZapretTestResult, ZapretView};
use crate::ui::widgets::{draw_toast_banner, lerp_color};

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum NavTab {
    Dashboard,
    Servers,
    Zapret,
    Routing,
    Logs,
    Settings,
}

struct ConnectInfo {
    uses_tun: bool,
    http_port: u16,
    socks_port: u16,
    zapret_running: bool,
}

#[derive(Clone, Copy)]
enum ToastAction {
    OpenTab(NavTab),
}

struct ToastNotice {
    message: String,
    is_error: bool,
    action_label: Option<String>,
    action: Option<ToastAction>,
    created_at: Instant,
}

enum BgEvent {
    ConnectDone(u64, Result<ConnectInfo, String>),
    DisconnectDone(u64, Result<bool, String>),
    ZapretToggleDone(Result<bool, String>),
    PingResult(String, Option<u32>),
    PingDone,
    XrayDlProgress(String),
    XrayVersion(PathBuf, String),
    XrayDlDone(Result<PathBuf, String>),
    ZapretDlProgress(String),
    ZapretDlDone(Result<PathBuf, String>),
    SubDone(Option<String>, String, Result<SubFetchResult, String>),
    IpsetDone(Result<(), String>),
    HostsDone(Result<String, String>),
    ZapretTestProgress(String),
    ZapretTestItem(ZapretTestResult),
    ZapretTestDone,
    ExternalIpDone(u64, Option<(String, String)>),
    ServiceCheckItem(u64, String, Option<u32>),
    ServiceCheckDone(u64),
}

pub struct CheburNetApp {
    theme: Theme,
    active_tab: NavTab,
    settings: Settings,
    profiles: Vec<Profile>,
    logger: AppLogger,
    xray_service: XrayService,
    zapret_service: ZapretService,
    connection_state: ConnectionState,
    connection_start: Option<Instant>,
    available_scripts: Vec<PathBuf>,
    detected_xray: Option<PathBuf>,
    xray_version: String,
    uses_tun: bool,
    active_http_port: u16,
    active_socks_port: u16,
    cached_zapret_running: bool,
    is_toggling_zapret: bool,
    restart_zapret_after_stop: bool,
    session_id: u64,
    reconnect_pending: bool,
    failed_connection_ids: HashSet<String>,
    connection_cancel: Arc<AtomicBool>,
    lifecycle_lock: Arc<Mutex<()>>,
    shutting_down: Arc<AtomicBool>,
    kill_switch_active: bool,
    user_explicit_stop_zapret: bool,
    last_status_poll: Instant,

    // Traffic & IP monitor
    last_rx_bytes: u64,
    last_tx_bytes: u64,
    last_traffic_sample: Instant,
    rx_speed_bps: f64,
    tx_speed_bps: f64,
    external_ip: Option<(String, String)>,
    is_checking_ip: bool,

    // Search, modals, inline rename & filters
    server_search: String,
    show_import_modal: bool,
    import_name_input: String,
    import_text_input: String,
    import_status_msg: String,
    renaming_profile_id: Option<String>,
    renaming_sub_idx: Option<usize>,
    rename_buffer: String,
    qr_modal: Option<(String, String)>,
    show_add_service: bool,
    new_service_input: String,
    domain_tab: DomainListTab,
    routing_target_profile_id: Option<String>,
    new_domain_input: String,
    new_app_input: String,
    zapret_list_tab: ZapretListTab,
    new_zapret_domain: String,
    log_filter: LogFilter,

    // Toast notification
    toast: Option<ToastNotice>,

    // Async state indicators
    bg_rx: Receiver<BgEvent>,
    bg_tx: Sender<BgEvent>,
    is_pinging: bool,
    pending_ping_ids: HashSet<String>,
    failed_ping_ids: HashSet<String>,
    is_downloading_xray: bool,
    xray_dl_msg: String,
    is_downloading_zapret: bool,
    is_updating_sub: bool,
    pending_auto_subs: VecDeque<(Option<String>, String)>,
    is_testing_zapret: bool,
    zapret_test_progress: String,
    zapret_test_results: Vec<ZapretTestResult>,
    zapret_test_cancel: Arc<AtomicBool>,
    is_checking_services: bool,
    service_states: HashMap<String, ServiceCheckState>,

    // Caches to eliminate idle allocations / disk writes
    cached_log_version: u64,
    cached_log_entries: Vec<LogEntry>,
    last_saved_settings_json: String,
    last_saved_profiles_json: String,

    last_save: Instant,
    frame_count: usize,
    last_window_repair: Option<Instant>,
}

impl CheburNetApp {
    pub const DEFAULT_WINDOW_SIZE: [f32; 2] = [560.0, 760.0];
    pub const MIN_WINDOW_SIZE: [f32; 2] = [470.0, 600.0];

    pub fn new(ctx: &egui::Context) -> Self {
        let theme = Theme::default();
        theme.apply(ctx);

        let mut settings = ConfigManager::load_settings();
        let profiles = ConfigManager::load_profiles();
        let logger = AppLogger::new();

        let detected_xray = XrayService::detect_binary(&settings.xray_binary_path);
        let xray_version = String::new();

        let detected_zapret_dir = ZapretService::detect_dir(&settings.zapret.install_dir);
        let mut available_scripts = Vec::new();
        if let Some(ref d) = detected_zapret_dir {
            if settings.zapret.install_dir.is_empty() {
                settings.zapret.install_dir = d.to_string_lossy().to_string();
            }
            available_scripts = ZapretService::list_scripts(d);
            if settings.zapret.selected_script.is_empty() && !available_scripts.is_empty() {
                settings.zapret.selected_script =
                    available_scripts[0].to_string_lossy().to_string();
            }
        }

        let is_screenshot = std::env::var("CHEBURNET_SCREENSHOT").is_ok();
        if !is_screenshot {
            // Ensure no stale VPN / Xray / Zapret / Proxy / Kill Switch from any prior crash stays active
            XrayService::cleanup_stale();
            ZapretService::cleanup_stale();
            let _ = SystemProxy::disable();
            disable_kill_switch_firewall();
        }

        let (bg_tx, bg_rx) = channel();
        if let Some(path) = detected_xray.clone() {
            let tx = bg_tx.clone();
            std::thread::spawn(move || {
                let version = XrayService::get_version(&path);
                let _ = tx.send(BgEvent::XrayVersion(path, version));
            });
        }

        if !profiles.is_empty()
            && !profiles
                .iter()
                .any(|p| p.id == settings.selected_profile_id)
        {
            settings.selected_profile_id = profiles[0].id.clone();
        }

        let (rx0, tx0) = get_network_bytes();
        let xray_service = XrayService::new(logger.clone());
        let zapret_service = ZapretService::new(logger.clone());

        if detected_xray.is_none() {
            logger.push(
                LogSource::System,
                "CheburNet готов (Xray будет загружен при подключении)",
            );
        } else {
            logger.push(LogSource::System, "CheburNet готов. Xray найден.");
        }

        let init_settings_json = serde_json::to_string_pretty(&settings).unwrap_or_default();
        let init_profiles_json = serde_json::to_string_pretty(&profiles).unwrap_or_default();

        let mut app = Self {
            theme,
            active_tab: NavTab::Dashboard,
            settings,
            profiles,
            logger,
            xray_service,
            zapret_service,
            connection_state: ConnectionState::Disconnected,
            connection_start: None,
            available_scripts,
            detected_xray,
            xray_version,
            uses_tun: false,
            active_http_port: 0,
            active_socks_port: 0,
            cached_zapret_running: false,
            is_toggling_zapret: false,
            restart_zapret_after_stop: false,
            session_id: 0,
            reconnect_pending: false,
            failed_connection_ids: HashSet::new(),
            connection_cancel: Arc::new(AtomicBool::new(false)),
            lifecycle_lock: Arc::new(Mutex::new(())),
            shutting_down: Arc::new(AtomicBool::new(false)),
            kill_switch_active: false,
            user_explicit_stop_zapret: false,
            last_status_poll: Instant::now() - Duration::from_secs(10),
            last_rx_bytes: rx0,
            last_tx_bytes: tx0,
            last_traffic_sample: Instant::now(),
            rx_speed_bps: 0.0,
            tx_speed_bps: 0.0,
            external_ip: None,
            is_checking_ip: false,
            server_search: String::new(),
            show_import_modal: false,
            import_name_input: String::new(),
            import_text_input: String::new(),
            import_status_msg: String::new(),
            renaming_profile_id: None,
            renaming_sub_idx: None,
            rename_buffer: String::new(),
            qr_modal: None,
            show_add_service: false,
            new_service_input: String::new(),
            domain_tab: DomainListTab::Direct,
            routing_target_profile_id: None,
            new_domain_input: String::new(),
            new_app_input: String::new(),
            zapret_list_tab: ZapretListTab::GeneralUser,
            new_zapret_domain: String::new(),
            log_filter: LogFilter::All,
            toast: None,
            bg_rx,
            bg_tx,
            is_pinging: false,
            pending_ping_ids: HashSet::new(),
            failed_ping_ids: HashSet::new(),
            is_downloading_xray: false,
            xray_dl_msg: String::new(),
            is_downloading_zapret: false,
            is_updating_sub: false,
            pending_auto_subs: VecDeque::new(),
            is_testing_zapret: false,
            zapret_test_progress: String::new(),
            zapret_test_results: Vec::new(),
            zapret_test_cancel: Arc::new(AtomicBool::new(false)),
            is_checking_services: false,
            service_states: HashMap::new(),
            cached_log_version: 0,
            cached_log_entries: Vec::new(),
            last_saved_settings_json: init_settings_json,
            last_saved_profiles_json: init_profiles_json,
            last_save: Instant::now(),
            frame_count: 0,
            last_window_repair: None,
        };

        if !is_screenshot {
            // Queue auto-updates for subscriptions whose update interval has elapsed
            let now_ts = chrono::Utc::now().timestamp().max(0) as u64;
            for sub in &app.settings.subscriptions {
                if sub.update_interval_hours > 0 {
                    let due = sub.last_updated_ts == 0
                        || now_ts.saturating_sub(sub.last_updated_ts)
                            >= (sub.update_interval_hours as u64) * 3600;
                    if due {
                        app.pending_auto_subs
                            .push_back((Some(sub.name.clone()), sub.url.clone()));
                    }
                }
            }
            if let Some((n, u)) = app.pending_auto_subs.pop_front() {
                app.fetch_subscription_async(n, u);
            }
        }

        if app.settings.vpn.auto_connect && !is_screenshot {
            app.connect_async();
        }

        app
    }

    fn show_toast(
        &mut self,
        msg: impl Into<String>,
        is_error: bool,
        action: Option<(&str, ToastAction)>,
    ) {
        self.toast = Some(ToastNotice {
            message: msg.into(),
            is_error,
            action_label: action.map(|(lbl, _)| lbl.to_string()),
            action: action.map(|(_, act)| act),
            created_at: Instant::now(),
        });
    }

    fn refresh_xray_detection(&mut self) {
        self.detected_xray = XrayService::detect_binary(&self.settings.xray_binary_path);
        self.xray_version.clear();
        if let Some(path) = self.detected_xray.clone() {
            let tx = self.bg_tx.clone();
            std::thread::spawn(move || {
                let version = XrayService::get_version(&path);
                let _ = tx.send(BgEvent::XrayVersion(path, version));
            });
        }
    }

    fn start_download_xray(&mut self, connect_after: bool) {
        if self.is_downloading_xray {
            return;
        }
        if !connect_after && self.connection_state != ConnectionState::Disconnected {
            self.show_toast("Отключите VPN перед обновлением Xray", false, None);
            return;
        }
        self.is_downloading_xray = true;
        self.xray_dl_msg = "Подготовка загрузки Xray-core...".to_string();
        let tx = self.bg_tx.clone();
        std::thread::spawn(move || {
            let res = CoreDownloader::download_xray(|msg| {
                let _ = tx.send(BgEvent::XrayDlProgress(msg.to_string()));
            });
            let mapped = res.map_err(|e| e.to_string());
            let _ = tx.send(BgEvent::XrayDlDone(mapped));
        });
    }

    fn start_download_zapret(&mut self) {
        if self.is_downloading_zapret {
            return;
        }
        if self.cached_zapret_running || self.is_toggling_zapret || self.is_testing_zapret {
            self.show_toast("Остановите Zapret перед обновлением", false, None);
            return;
        }
        self.is_downloading_zapret = true;
        let tx = self.bg_tx.clone();
        std::thread::spawn(move || {
            let res = CoreDownloader::download_zapret(|msg| {
                let _ = tx.send(BgEvent::ZapretDlProgress(msg.to_string()));
            });
            let mapped = res.map_err(|e| e.to_string());
            let _ = tx.send(BgEvent::ZapretDlDone(mapped));
        });
    }

    fn connect_async(&mut self) {
        if self.is_testing_zapret {
            self.show_toast(
                "Дождитесь завершения проверки Zapret или остановите её",
                false,
                None,
            );
            return;
        }
        if matches!(
            self.connection_state,
            ConnectionState::Connecting | ConnectionState::Disconnecting
        ) {
            self.reconnect_pending = true;
            return;
        }

        let profile_opt = self
            .profiles
            .iter()
            .find(|p| p.id == self.settings.selected_profile_id)
            .cloned();

        if profile_opt.is_none() {
            self.show_toast(
                "Выберите сервер перед подключением",
                true,
                Some(("Серверы", ToastAction::OpenTab(NavTab::Servers))),
            );
            self.logger
                .push(LogSource::System, "Ошибка: сервер не выбран.");
            return;
        }

        let xray_path_opt = XrayService::detect_binary(&self.settings.xray_binary_path)
            .or_else(|| self.detected_xray.clone());
        if xray_path_opt.is_none() || self.is_downloading_xray {
            self.connection_state = ConnectionState::Connecting;
            self.logger.push(
                LogSource::System,
                "Xray-core не найден, запускаю загрузку...",
            );
            self.start_download_xray(true);
            return;
        }

        self.toast = None;
        self.kill_switch_active = false;
        self.external_ip = None;
        self.is_checking_ip = false;
        self.is_checking_services = false;
        self.service_states.clear();
        self.session_id += 1;
        let session_id = self.session_id;
        self.reconnect_pending = false;
        self.connection_cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.connection_cancel.clone();
        let lifecycle_lock = self.lifecycle_lock.clone();
        let shutting_down = self.shutting_down.clone();
        self.connection_state = ConnectionState::Connecting;

        let settings = self.settings.clone();
        let xray_service = self.xray_service.clone();
        let zapret_service = self.zapret_service.clone();
        let logger = self.logger.clone();
        let explicit_stop_zapret = self.user_explicit_stop_zapret;
        let tx = self.bg_tx.clone();

        std::thread::spawn(move || {
            let _operation = lifecycle_lock.lock().unwrap();
            let mut started_zapret = false;
            let res: Result<ConnectInfo, String> = (|| {
                if cancel.load(Ordering::Relaxed) || shutting_down.load(Ordering::Relaxed) {
                    return Err("Подключение отменено".into());
                }
                disable_kill_switch_firewall();
                xray_service.stop();
                let profile = profile_opt.ok_or_else(|| "Сервер не выбран".to_string())?;
                let xray_path = xray_path_opt.ok_or_else(|| "Xray-core не найден".to_string())?;

                // 1. Start Zapret first (if autostart enabled or already running) so Xray knows zapret_active!
                let mut zapret_running = zapret_service.is_running();
                if settings.zapret.enabled
                    && settings.zapret.autostart_with_app
                    && !explicit_stop_zapret
                    && !zapret_running
                    && !settings.zapret.selected_script.is_empty()
                {
                    let script_path = PathBuf::from(&settings.zapret.selected_script);
                    if let Some(root) = script_path.parent() {
                        ZapretService::apply_options(
                            root,
                            &settings.zapret.game_filter,
                            settings.zapret.ipset_filter,
                        );
                    }
                    match zapret_service.start(&script_path) {
                        Ok(_) => {
                            std::thread::sleep(Duration::from_millis(160));
                            zapret_running = zapret_service.is_running();
                            started_zapret = zapret_running;
                            if zapret_running {
                                logger.push(LogSource::System, "Zapret DPI запущен.");
                            }
                        }
                        Err(e) => {
                            logger.push(LogSource::Zapret, &format!("Ошибка запуска: {}", e));
                        }
                    }
                }

                // 2. Build Xray config — if Zapret is running, everything Zapret handles goes direct (never through VPN!)
                let built =
                    XrayConfigBuilder::build(&profile, &settings, Some(&xray_path), zapret_running)
                        .map_err(|e| format!("Ошибка конфигурации: {}", e))?;

                let socks_port = built.socks_port;
                let http_port = built.http_port;
                let uses_tun = built.uses_tun;

                logger.push(
                    LogSource::System,
                    &format!(
                        "Запуск Xray ({}, SOCKS :{}, HTTP :{}, {}{})",
                        profile.name,
                        socks_port,
                        http_port,
                        if uses_tun { "TUN" } else { "Proxy" },
                        if zapret_running {
                            " + Zapret bypass"
                        } else {
                            ""
                        }
                    ),
                );

                xray_service
                    .start(&xray_path, &built.path, built.asset_dir.as_deref())
                    .map_err(|e| format!("Не удалось запустить Xray: {}", e))?;

                let deadline = Instant::now() + Duration::from_secs(8);
                let mut ready = false;
                while Instant::now() < deadline {
                    if cancel.load(Ordering::Relaxed) {
                        return Err("Подключение отменено".into());
                    }
                    if !xray_service.is_running() {
                        let err_detail = logger
                            .last_error(LogSource::Xray)
                            .unwrap_or_else(|| "Xray завершился сразу после запуска".to_string());
                        let _ = SystemProxy::disable();
                        return Err(err_detail);
                    }
                    if [socks_port, http_port].iter().all(|port| {
                        TcpStream::connect_timeout(
                            &([127, 0, 0, 1], *port).into(),
                            Duration::from_millis(60),
                        )
                        .is_ok()
                    }) {
                        ready = true;
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }

                if !ready {
                    return Err("Xray не открыл локальные порты за 8 секунд. Проверьте журнал и конфигурацию.".into());
                }

                if !xray_service.is_running() {
                    let err_detail = logger
                        .last_error(LogSource::Xray)
                        .unwrap_or_else(|| "Xray завершился при старте".to_string());
                    let _ = SystemProxy::disable();
                    return Err(err_detail);
                }

                if !uses_tun {
                    SystemProxy::enable(http_port, socks_port)
                        .map_err(|e| format!("System Proxy: {}", e))?;
                } else {
                    let _ = SystemProxy::disable();
                }

                Ok(ConnectInfo {
                    uses_tun,
                    http_port,
                    socks_port,
                    zapret_running,
                })
            })();
            if res.is_err() || cancel.load(Ordering::Relaxed) {
                xray_service.stop();
                let _ = SystemProxy::disable();
                if started_zapret {
                    zapret_service.stop();
                }
            }
            let _ = tx.send(BgEvent::ConnectDone(session_id, res));
        });
    }

    fn disconnect_async(&mut self) {
        self.kill_switch_active = false;
        self.stop_vpn_async(false);
    }

    fn stop_vpn_async(&mut self, block_traffic: bool) {
        self.connection_cancel.store(true, Ordering::Relaxed);
        self.reconnect_pending = false;
        self.session_id += 1;
        let session_id = self.session_id;
        let lifecycle_lock = self.lifecycle_lock.clone();
        self.connection_state = ConnectionState::Disconnecting;
        self.external_ip = None;
        self.is_checking_ip = false;
        self.is_checking_services = false;
        self.service_states.clear();
        let xray_service = self.xray_service.clone();
        let logger = self.logger.clone();
        let tx = self.bg_tx.clone();

        std::thread::spawn(move || {
            let _operation = lifecycle_lock.lock().unwrap();
            xray_service.stop();
            let mut result = SystemProxy::disable()
                .map(|_| block_traffic)
                .map_err(|e| e.to_string());
            if block_traffic {
                if !enable_kill_switch_firewall() {
                    result = Err(
                        "Не удалось включить Kill Switch. Запустите CheburNet от администратора."
                            .into(),
                    );
                }
            } else {
                disable_kill_switch_firewall();
            }
            logger.push(LogSource::System, "VPN остановлен.");
            let _ = tx.send(BgEvent::DisconnectDone(session_id, result));
        });
    }

    fn check_external_ip_async(&mut self) {
        if self.is_checking_ip || self.connection_state != ConnectionState::Connected {
            return;
        }
        self.is_checking_ip = true;
        let http_port = if self.uses_tun {
            None
        } else {
            Some(self.active_http_port)
        };
        let tx = self.bg_tx.clone();
        let session_id = self.session_id;
        std::thread::spawn(move || {
            let res = Pinger::fetch_external_ip(http_port);
            let _ = tx.send(BgEvent::ExternalIpDone(session_id, res));
        });
    }

    fn toggle_connection(&mut self) {
        match self.connection_state {
            ConnectionState::Disconnected => {
                self.failed_connection_ids.clear();
                self.connect_async();
            }
            ConnectionState::Connected => self.disconnect_async(),
            ConnectionState::Connecting => self.disconnect_async(),
            ConnectionState::Disconnecting => {}
        }
    }

    fn try_failover(&mut self) -> bool {
        if !self.settings.vpn.auto_failover {
            return false;
        }
        self.failed_connection_ids
            .insert(self.settings.selected_profile_id.clone());
        let next = self
            .profiles
            .iter()
            .filter(|p| !self.failed_connection_ids.contains(&p.id))
            .min_by_key(|p| p.latency_ms.unwrap_or(u32::MAX));
        if let Some(profile) = next {
            self.logger.push(
                LogSource::System,
                &format!("Переключение на резервный сервер: {}", profile.name),
            );
            self.settings.selected_profile_id = profile.id.clone();
            self.connection_state = ConnectionState::Disconnected;
            self.connect_async();
            true
        } else {
            self.logger.push(
                LogSource::System,
                "Ошибка: доступные резервные серверы закончились.",
            );
            false
        }
    }

    fn toggle_zapret_async(&mut self) {
        if self.is_toggling_zapret || self.is_testing_zapret || self.is_downloading_zapret {
            return;
        }
        let currently_running = self.cached_zapret_running;
        let script_str = self.settings.zapret.selected_script.clone();
        let gf = self.settings.zapret.game_filter.clone();
        let ipset = self.settings.zapret.ipset_filter;
        let zapret_service = self.zapret_service.clone();
        let logger = self.logger.clone();
        let tx = self.bg_tx.clone();
        let lifecycle_lock = self.lifecycle_lock.clone();
        let shutting_down = self.shutting_down.clone();

        if currently_running {
            self.is_toggling_zapret = true;
            self.user_explicit_stop_zapret = true;
            std::thread::spawn(move || {
                let _operation = lifecycle_lock.lock().unwrap();
                if shutting_down.load(Ordering::Relaxed) {
                    return;
                }
                zapret_service.stop();
                logger.push(LogSource::System, "Zapret остановлен.");
                let _ = tx.send(BgEvent::ZapretToggleDone(Ok(false)));
            });
        } else if !script_str.is_empty() {
            self.is_toggling_zapret = true;
            self.user_explicit_stop_zapret = false;
            std::thread::spawn(move || {
                let _operation = lifecycle_lock.lock().unwrap();
                if shutting_down.load(Ordering::Relaxed) {
                    return;
                }
                let script_path = PathBuf::from(&script_str);
                if let Some(root) = script_path.parent() {
                    ZapretService::apply_options(root, &gf, ipset);
                }
                match zapret_service.start(&script_path) {
                    Ok(_) => {
                        std::thread::sleep(Duration::from_millis(200));
                        let ok = zapret_service.is_running();
                        if ok {
                            logger.push(LogSource::System, "Zapret запущен.");
                            let _ = tx.send(BgEvent::ZapretToggleDone(Ok(true)));
                        } else {
                            let err_detail =
                                logger.last_error(LogSource::Zapret).unwrap_or_else(|| {
                                    "winws.exe закрылся сразу после запуска".to_string()
                                });
                            let _ = tx.send(BgEvent::ZapretToggleDone(Err(err_detail)));
                        }
                    }
                    Err(e) => {
                        let err_str = e.to_string();
                        logger.push(LogSource::Zapret, &format!("Ошибка: {}", err_str));
                        let _ = tx.send(BgEvent::ZapretToggleDone(Err(err_str)));
                    }
                }
            });
        } else {
            self.active_tab = NavTab::Zapret;
        }
    }

    fn set_zapret_directory(&mut self, directory: String) {
        let previous_name = PathBuf::from(&self.settings.zapret.selected_script)
            .file_name()
            .map(|name| name.to_owned());
        let root =
            ZapretService::detect_dir(&directory).unwrap_or_else(|| PathBuf::from(directory));
        self.settings.zapret.install_dir = root.to_string_lossy().into_owned();
        self.available_scripts = ZapretService::list_scripts(&root);
        self.settings.zapret.selected_script = self
            .available_scripts
            .iter()
            .find(|path| path.file_name() == previous_name.as_deref())
            .or_else(|| self.available_scripts.first())
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        if self.cached_zapret_running || self.is_toggling_zapret {
            self.restart_zapret_after_stop = true;
            if !self.is_toggling_zapret {
                self.toggle_zapret_async();
            }
        }
    }

    fn check_services_async(&mut self) {
        if self.is_checking_services || self.settings.service_checks.is_empty() {
            return;
        }
        self.is_checking_services = true;
        self.service_states.clear();
        for svc in &self.settings.service_checks {
            self.service_states
                .insert(svc.url.clone(), ServiceCheckState::Checking);
        }

        let targets = self.settings.service_checks.clone();
        let http_port = if self.connection_state == ConnectionState::Connected && !self.uses_tun {
            Some(self.active_http_port)
        } else {
            None
        };
        let tx = self.bg_tx.clone();
        let session_id = self.session_id;

        std::thread::spawn(move || {
            let mut handles = Vec::with_capacity(targets.len());
            for svc in targets {
                let tx_item = tx.clone();
                handles.push(std::thread::spawn(move || {
                    let res = Pinger::check_service(&svc.url, http_port);
                    let _ = tx_item.send(BgEvent::ServiceCheckItem(session_id, svc.url, res));
                }));
            }
            for h in handles {
                let _ = h.join();
            }
            let _ = tx.send(BgEvent::ServiceCheckDone(session_id));
        });
    }

    fn ping_all_servers(&mut self) {
        if self.is_pinging || self.profiles.is_empty() {
            return;
        }
        self.is_pinging = true;
        self.pending_ping_ids = self.profiles.iter().map(|p| p.id.clone()).collect();
        self.failed_ping_ids.clear();

        let xray_opt = XrayService::detect_binary(&self.settings.xray_binary_path)
            .or_else(|| self.detected_xray.clone());
        let profiles_snap = self.profiles.clone();
        let tx = self.bg_tx.clone();

        if let Some(xray_bin) = xray_opt {
            std::thread::spawn(move || {
                let tx_cb = tx.clone();
                Pinger::ping_all_via_xray(&xray_bin, &profiles_snap, move |id, ms| {
                    let _ = tx_cb.send(BgEvent::PingResult(id, ms));
                });
                let _ = tx.send(BgEvent::PingDone);
            });
        } else {
            let targets: VecDeque<(String, String, u16)> = profiles_snap
                .iter()
                .map(|p| (p.id.clone(), p.host.clone(), p.port))
                .collect();
            std::thread::spawn(move || {
                let queue = Arc::new(std::sync::Mutex::new(targets));
                let worker_count = 6usize.min(queue.lock().unwrap().len()).max(1);
                let mut handles = Vec::with_capacity(worker_count);
                for _ in 0..worker_count {
                    let q = Arc::clone(&queue);
                    let tx_item = tx.clone();
                    handles.push(std::thread::spawn(move || loop {
                        let job = { q.lock().unwrap().pop_front() };
                        let Some((id, host, port)) = job else {
                            break;
                        };
                        let res = Pinger::ping(&host, port, Duration::from_millis(2500));
                        let _ = tx_item.send(BgEvent::PingResult(id, res));
                    }));
                }
                for h in handles {
                    let _ = h.join();
                }
                let _ = tx.send(BgEvent::PingDone);
            });
        }
    }

    fn select_fastest_server(&mut self) {
        let fastest = self
            .profiles
            .iter()
            .filter_map(|p| p.latency_ms.map(|ms| (p.id.clone(), p.name.clone(), ms)))
            .min_by_key(|(_, _, ms)| *ms);

        if let Some((best_id, best_name, ms)) = fastest {
            let changed = self.settings.selected_profile_id != best_id;
            self.settings.selected_profile_id = best_id;
            self.show_toast(format!("Выбран: {} ({} ms)", best_name, ms), false, None);
            if changed
                && matches!(
                    self.connection_state,
                    ConnectionState::Connected | ConnectionState::Connecting
                )
            {
                self.logger.push(
                    LogSource::System,
                    &format!("Выбран быстрый сервер: {} ({} ms)", best_name, ms),
                );
                self.connect_async();
            }
        }
    }

    fn fetch_subscription_async(&mut self, custom_name: Option<String>, url: String) {
        if self.is_updating_sub {
            return;
        }
        self.is_updating_sub = true;
        self.import_status_msg = "Загрузка...".to_string();
        let tx = self.bg_tx.clone();
        let name_for_req = custom_name.clone();
        std::thread::spawn(move || {
            let res = SubscriptionManager::fetch_and_parse(&url, name_for_req.as_deref())
                .map_err(|e| e.to_string());
            let _ = tx.send(BgEvent::SubDone(custom_name, url, res));
        });
    }

    fn start_zapret_test_all(&mut self) {
        if self.is_testing_zapret
            || self.is_toggling_zapret
            || self.is_downloading_zapret
            || self.available_scripts.is_empty()
        {
            return;
        }
        if self.connection_state != ConnectionState::Disconnected || self.cached_zapret_running {
            self.show_toast(
                "Отключите VPN и Zapret перед проверкой сценариев",
                false,
                None,
            );
            return;
        }
        self.is_testing_zapret = true;
        self.zapret_test_results.clear();
        self.zapret_test_cancel.store(false, Ordering::Relaxed);

        let scripts = self.available_scripts.clone();
        let cancel = Arc::clone(&self.zapret_test_cancel);
        let tx = self.bg_tx.clone();
        let gf = self.settings.zapret.game_filter.clone();
        let ipset = self.settings.zapret.ipset_filter;
        let logger = self.logger.clone();
        let lifecycle_lock = self.lifecycle_lock.clone();

        std::thread::spawn(move || {
            let _operation = lifecycle_lock.lock().unwrap();
            let tester = ZapretService::new(logger);
            let total = scripts.len();
            for (i, script) in scripts.iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let sname = script
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let _ = tx.send(BgEvent::ZapretTestProgress(format!(
                    "Тест {}/{}: {}",
                    i + 1,
                    total,
                    sname
                )));

                if let Some(root) = script.parent() {
                    ZapretService::apply_options(root, &gf, ipset);
                }

                if tester.start(script).is_err() {
                    let _ = tx.send(BgEvent::ZapretTestItem(ZapretTestResult {
                        script_name: sname,
                        script_path: script.to_string_lossy().to_string(),
                        youtube_ok: false,
                        discord_ok: false,
                        detail: "Ошибка запуска".to_string(),
                    }));
                    continue;
                }

                std::thread::sleep(Duration::from_millis(1200));

                let yt_ok = ureq::get("https://www.youtube.com/generate_204")
                    .timeout(Duration::from_secs(4))
                    .call()
                    .is_ok();
                let dc_ok = ureq::get("https://discord.com/api/v10/gateway")
                    .timeout(Duration::from_secs(4))
                    .call()
                    .is_ok();

                tester.stop();

                let detail = match (yt_ok, dc_ok) {
                    (true, true) => "YT OK • DC OK".to_string(),
                    (true, false) => "YT OK • DC Fail".to_string(),
                    (false, true) => "YT Fail • DC OK".to_string(),
                    (false, false) => "Недоступно".to_string(),
                };

                let _ = tx.send(BgEvent::ZapretTestItem(ZapretTestResult {
                    script_name: sname,
                    script_path: script.to_string_lossy().to_string(),
                    youtube_ok: yt_ok,
                    discord_ok: dc_ok,
                    detail,
                }));
            }
            tester.stop();
            let _ = tx.send(BgEvent::ZapretTestDone);
        });
    }

    fn process_bg_events(&mut self) {
        while let Ok(ev) = self.bg_rx.try_recv() {
            match ev {
                BgEvent::ConnectDone(id, _) if id != self.session_id => continue,
                BgEvent::ConnectDone(_, res) => match res {
                    Ok(info) => {
                        self.uses_tun = info.uses_tun;
                        self.active_http_port = info.http_port;
                        self.active_socks_port = info.socks_port;
                        self.cached_zapret_running = info.zapret_running;
                        self.connection_state = ConnectionState::Connected;
                        if self.settings.vpn.tun_mode && !self.uses_tun {
                            self.show_toast("Работает системный прокси. Для TUN нужны Wintun и права администратора — обновите Xray в настройках.", false, Some(("Настройки", ToastAction::OpenTab(NavTab::Settings))));
                        }
                        let (rx, tx) = get_network_bytes();
                        self.last_rx_bytes = rx;
                        self.last_tx_bytes = tx;
                        self.last_traffic_sample = Instant::now();
                        self.rx_speed_bps = 0.0;
                        self.tx_speed_bps = 0.0;
                        self.connection_start = Some(Instant::now());
                        self.check_external_ip_async();
                    }
                    Err(err_msg) => {
                        self.connection_state = ConnectionState::Disconnected;
                        self.connection_start = None;
                        self.uses_tun = false;
                        self.active_http_port = 0;
                        self.active_socks_port = 0;
                        self.external_ip = None;
                        self.is_checking_ip = false;
                        self.logger.push(
                            LogSource::System,
                            &format!("Ошибка подключения: {}", err_msg),
                        );
                        if self.reconnect_pending || self.try_failover() {
                            continue;
                        }
                        self.show_toast(
                            err_msg,
                            true,
                            Some(("Журнал", ToastAction::OpenTab(NavTab::Logs))),
                        );
                    }
                },
                BgEvent::DisconnectDone(id, _) if id != self.session_id => continue,
                BgEvent::DisconnectDone(_, result) => {
                    self.connection_state = ConnectionState::Disconnected;
                    self.connection_start = None;
                    self.uses_tun = false;
                    self.active_http_port = 0;
                    self.active_socks_port = 0;
                    self.external_ip = None;
                    self.is_checking_ip = false;
                    match result {
                        Ok(true) => {
                            self.kill_switch_active = true;
                            self.show_toast(
                                "VPN оборвался — Kill Switch заблокировал трафик",
                                true,
                                Some(("Журнал", ToastAction::OpenTab(NavTab::Logs))),
                            );
                        }
                        Ok(false) => {
                            self.kill_switch_active = false;
                        }
                        Err(error) => {
                            self.kill_switch_active = false;
                            self.show_toast(
                                error,
                                true,
                                Some(("Журнал", ToastAction::OpenTab(NavTab::Logs))),
                            );
                        }
                    }
                }
                BgEvent::ZapretToggleDone(res) => {
                    self.is_toggling_zapret = false;
                    match res {
                        Ok(running) => {
                            self.cached_zapret_running = running;
                            if self.restart_zapret_after_stop {
                                if !running {
                                    self.restart_zapret_after_stop = false;
                                }
                                if running || !self.settings.zapret.selected_script.is_empty() {
                                    self.toggle_zapret_async();
                                    continue;
                                }
                            }
                            // Hot-reload Xray if VPN is active so Zapret bypass rules update immediately
                            if self.connection_state == ConnectionState::Connected {
                                self.logger.push(
                                LogSource::System,
                                if running {
                                    "Zapret запущен — обновляю маршруты VPN (трафик Zapret идёт в обход VPN)"
                                } else {
                                    "Zapret остановлен — обновляю маршруты VPN"
                                },
                            );
                                self.connect_async();
                            }
                        }
                        Err(err) => {
                            self.restart_zapret_after_stop = false;
                            self.cached_zapret_running = false;
                            if matches!(
                                self.connection_state,
                                ConnectionState::Connected | ConnectionState::Connecting
                            ) {
                                self.connect_async();
                            }
                            if is_elevation_error(&err) {
                                self.show_toast("Zapret требует прав администратора", true, None);
                            } else {
                                self.show_toast(
                                    err,
                                    true,
                                    Some(("Журнал", ToastAction::OpenTab(NavTab::Logs))),
                                );
                            }
                        }
                    }
                }
                BgEvent::PingResult(id, ms) => {
                    self.pending_ping_ids.remove(&id);
                    if ms.is_none() {
                        self.failed_ping_ids.insert(id.clone());
                    } else {
                        self.failed_ping_ids.remove(&id);
                    }
                    if let Some(p) = self.profiles.iter_mut().find(|p| p.id == id) {
                        p.latency_ms = ms;
                    }
                }
                BgEvent::PingDone => {
                    self.is_pinging = false;
                    for id in self.pending_ping_ids.drain() {
                        self.failed_ping_ids.insert(id.clone());
                        if let Some(p) = self.profiles.iter_mut().find(|p| p.id == id) {
                            p.latency_ms = None;
                        }
                    }
                    self.pending_ping_ids.clear();
                }
                BgEvent::ExternalIpDone(id, _) if id != self.session_id => continue,
                BgEvent::ExternalIpDone(_, ip_info) => {
                    self.is_checking_ip = false;
                    self.external_ip = ip_info;
                }
                BgEvent::ServiceCheckItem(id, _, _) if id != self.session_id => continue,
                BgEvent::ServiceCheckItem(_, url, res) => {
                    let st = match res {
                        Some(ms) => ServiceCheckState::Reachable(ms),
                        None => ServiceCheckState::Blocked,
                    };
                    self.service_states.insert(url, st);
                }
                BgEvent::ServiceCheckDone(id) if id != self.session_id => continue,
                BgEvent::ServiceCheckDone(_) => {
                    self.is_checking_services = false;
                }
                BgEvent::XrayDlProgress(msg) => {
                    self.xray_dl_msg = msg;
                }
                BgEvent::XrayVersion(path, version) => {
                    if self.detected_xray.as_ref() == Some(&path) {
                        self.xray_version = if version.is_empty() {
                            "версия недоступна".into()
                        } else {
                            version
                        };
                    }
                }
                BgEvent::XrayDlDone(res) => {
                    self.is_downloading_xray = false;
                    match res {
                        Ok(path) => {
                            self.detected_xray = Some(path.clone());
                            self.settings.xray_binary_path = path.to_string_lossy().to_string();
                            self.refresh_xray_detection();
                            self.xray_dl_msg.clear();
                            self.logger.push(LogSource::System, "Xray-core установлен.");
                            self.show_toast("Xray установлен", false, None);
                            if self.connection_state == ConnectionState::Connecting {
                                self.connection_state = ConnectionState::Disconnected;
                                self.connect_async();
                            }
                        }
                        Err(e) => {
                            self.xray_dl_msg.clear();
                            self.logger
                                .push(LogSource::System, &format!("Ошибка загрузки Xray: {}", e));
                            self.show_toast(
                                format!("Ошибка загрузки Xray: {}", e),
                                true,
                                Some(("Журнал", ToastAction::OpenTab(NavTab::Logs))),
                            );
                            if self.connection_state == ConnectionState::Connecting {
                                self.connection_state = ConnectionState::Disconnected;
                            }
                        }
                    }
                }
                BgEvent::ZapretDlProgress(msg) => {
                    self.logger.push(LogSource::Zapret, &msg);
                }
                BgEvent::ZapretDlDone(res) => {
                    self.is_downloading_zapret = false;
                    match res {
                        Ok(root) => {
                            let previous_script =
                                PathBuf::from(&self.settings.zapret.selected_script)
                                    .file_name()
                                    .map(|name| name.to_owned());
                            self.settings.zapret.install_dir = root.to_string_lossy().to_string();
                            self.available_scripts = ZapretService::list_scripts(&root);
                            if let Some(script) = self
                                .available_scripts
                                .iter()
                                .find(|p| p.file_name() == previous_script.as_deref())
                                .or_else(|| self.available_scripts.first())
                            {
                                self.settings.zapret.selected_script =
                                    script.to_string_lossy().to_string();
                            }
                            self.show_toast("Zapret обновлён", false, None);
                        }
                        Err(e) => {
                            self.show_toast(format!("Ошибка Zapret: {}", e), true, None);
                        }
                    }
                }
                BgEvent::SubDone(custom_name, url, res) => {
                    self.is_updating_sub = false;
                    match res {
                        Ok(fetched) => {
                            let sub_id = SubscriptionManager::sub_id(&url);
                            let existing_name = self
                                .settings
                                .subscriptions
                                .iter()
                                .find(|s| s.id == sub_id || s.url == url)
                                .map(|s| s.name.clone());

                            let mut final_name = custom_name
                                .filter(|s| !s.trim().is_empty())
                                .or(existing_name.clone())
                                .or(fetched.title)
                                .unwrap_or_else(|| {
                                    SubscriptionManager::fallback_name_from_url(&url)
                                });
                            let base_name = final_name.clone();
                            let mut suffix = 2;
                            while self
                                .settings
                                .subscriptions
                                .iter()
                                .any(|s| s.url != url && s.id != sub_id && s.name == final_name)
                            {
                                final_name = format!("{} ({})", base_name, suffix);
                                suffix += 1;
                            }

                            let count = fetched.profiles.len();
                            let prev_selected_name = self
                                .profiles
                                .iter()
                                .find(|p| p.id == self.settings.selected_profile_id)
                                .map(|p| p.name.clone());

                            let previous_profiles: Vec<_> = self
                                .profiles
                                .iter()
                                .filter(|p| {
                                    existing_name.as_ref().is_some_and(|n| p.source == *n)
                                        || p.source == final_name
                                })
                                .cloned()
                                .collect();
                            let selected_was_in_subscription = previous_profiles
                                .iter()
                                .any(|p| p.id == self.settings.selected_profile_id);

                            // Remove old profiles belonging to this subscription (by old or new name)
                            if let Some(ref old_n) = existing_name {
                                self.profiles.retain(|p| p.source != *old_n);
                            }
                            self.profiles.retain(|p| p.source != final_name);

                            let mut new_profiles = fetched.profiles;
                            SubscriptionManager::preserve_preferences(
                                &previous_profiles,
                                &mut new_profiles,
                            );
                            for p in &mut new_profiles {
                                p.source = final_name.clone();
                                let prefix = format!("{}:", sub_id);
                                if !p.id.starts_with(&prefix) {
                                    let old_id = p.id.clone();
                                    p.id = format!("{}{}", prefix, old_id);
                                    if self.settings.selected_profile_id == old_id
                                        && previous_profiles.iter().any(|old| old.id == old_id)
                                    {
                                        self.settings.selected_profile_id = p.id.clone();
                                    }
                                }
                            }
                            self.profiles.extend(new_profiles);

                            if !self
                                .profiles
                                .iter()
                                .any(|p| p.id == self.settings.selected_profile_id)
                            {
                                if let Some(ref prev_n) = prev_selected_name {
                                    if let Some(m) =
                                        self.profiles.iter().find(|p| p.name == *prev_n)
                                    {
                                        self.settings.selected_profile_id = m.id.clone();
                                    }
                                }
                                if !self
                                    .profiles
                                    .iter()
                                    .any(|p| p.id == self.settings.selected_profile_id)
                                {
                                    if let Some(first) = self.profiles.first() {
                                        self.settings.selected_profile_id = first.id.clone();
                                    }
                                }
                            }

                            let now_str = chrono::Local::now().format("%d.%m.%Y %H:%M").to_string();
                            let now_ts = chrono::Utc::now().timestamp().max(0) as u64;
                            if let Some(s) = self
                                .settings
                                .subscriptions
                                .iter_mut()
                                .find(|s| s.id == sub_id || s.url == url)
                            {
                                s.updated_at = now_str;
                                s.server_count = count;
                                s.name = final_name.clone();
                                s.happ_routing = fetched.happ_routing.clone();
                                s.upload_bytes = fetched.upload_bytes;
                                s.download_bytes = fetched.download_bytes;
                                s.total_bytes = fetched.total_bytes;
                                s.expire_ts = fetched.expire_ts;
                                s.update_interval_hours = fetched.update_interval_hours;
                                s.last_updated_ts = now_ts;
                            } else {
                                self.settings.subscriptions.push(Subscription {
                                    id: sub_id,
                                    name: final_name.clone(),
                                    url,
                                    updated_at: now_str,
                                    server_count: count,
                                    happ_routing: fetched.happ_routing.clone(),
                                    upload_bytes: fetched.upload_bytes,
                                    download_bytes: fetched.download_bytes,
                                    total_bytes: fetched.total_bytes,
                                    expire_ts: fetched.expire_ts,
                                    update_interval_hours: fetched.update_interval_hours,
                                    last_updated_ts: now_ts,
                                });
                            }

                            if let Some(ref hr) = fetched.happ_routing {
                                self.logger.push(
                                    LogSource::System,
                                    &format!("Загружены правила маршрутизации Happ ({})", hr.name),
                                );
                            }

                            self.import_text_input.clear();
                            self.import_name_input.clear();
                            self.import_status_msg.clear();
                            self.show_import_modal = false;
                            self.show_toast(
                                format!("Подписка «{}»: {} серверов", final_name, count),
                                false,
                                None,
                            );
                            if matches!(
                                self.connection_state,
                                ConnectionState::Connected | ConnectionState::Connecting
                            ) && selected_was_in_subscription
                            {
                                self.connect_async();
                            }

                            if let Some((n, u)) = self.pending_auto_subs.pop_front() {
                                self.fetch_subscription_async(n, u);
                            }
                        }
                        Err(e) => {
                            self.import_status_msg = format!("Ошибка: {}", e);
                            self.show_toast(
                                format!("Не удалось обновить подписку: {}", e),
                                true,
                                None,
                            );
                            if let Some((n, u)) = self.pending_auto_subs.pop_front() {
                                self.fetch_subscription_async(n, u);
                            }
                        }
                    }
                }
                BgEvent::IpsetDone(res) => match res {
                    Ok(_) => self.show_toast("Список ipset обновлён", false, None),
                    Err(e) => self.show_toast(format!("Ошибка ipset: {}", e), true, None),
                },
                BgEvent::HostsDone(res) => match res {
                    Ok(msg) => self.show_toast(msg, false, None),
                    Err(e) => self.show_toast(format!("Ошибка hosts: {}", e), true, None),
                },
                BgEvent::ZapretTestProgress(msg) => {
                    self.zapret_test_progress = msg;
                }
                BgEvent::ZapretTestItem(item) => {
                    self.zapret_test_results.push(item);
                }
                BgEvent::ZapretTestDone => {
                    self.is_testing_zapret = false;
                    self.zapret_test_progress.clear();
                    self.show_toast("Тестирование конфигов Zapret завершено", false, None);
                }
            }
        }
        if self.reconnect_pending
            && matches!(
                self.connection_state,
                ConnectionState::Connected | ConnectionState::Disconnected
            )
        {
            self.reconnect_pending = false;
            self.connect_async();
        }
    }

    fn poll_runtime(&mut self) {
        let now = Instant::now();
        if self.connection_state == ConnectionState::Connected
            && self
                .connection_start
                .is_some_and(|started| started.elapsed() >= Duration::from_secs(60))
        {
            self.failed_connection_ids.clear();
        }
        if let Some(ref t) = self.toast {
            let ttl = if t.is_error {
                Duration::from_secs(10)
            } else {
                Duration::from_secs(3)
            };
            if t.created_at.elapsed() > ttl {
                self.toast = None;
            }
        }

        // Only sample NIC bytes while Dashboard is visible & VPN connected
        if self.active_tab == NavTab::Dashboard
            && self.connection_state == ConnectionState::Connected
            && now.duration_since(self.last_traffic_sample) >= Duration::from_secs(1)
        {
            let dt = now.duration_since(self.last_traffic_sample).as_secs_f64();
            let (rx, tx) = get_network_bytes();
            if rx >= self.last_rx_bytes && tx >= self.last_tx_bytes && dt > 0.1 {
                self.rx_speed_bps = (rx - self.last_rx_bytes) as f64 / dt;
                self.tx_speed_bps = (tx - self.last_tx_bytes) as f64 / dt;
            }
            self.last_rx_bytes = rx;
            self.last_tx_bytes = tx;
            self.last_traffic_sample = now;
        }

        if self.last_status_poll.elapsed() > Duration::from_millis(1200) {
            self.last_status_poll = Instant::now();
            let prev_zp = self.cached_zapret_running;
            if !self.user_explicit_stop_zapret {
                self.cached_zapret_running = self.zapret_service.is_running();
            }
            if prev_zp != self.cached_zapret_running
                && !self.is_toggling_zapret
                && self.connection_state == ConnectionState::Connected
            {
                self.connect_async();
            }

            if self.connection_state == ConnectionState::Connected
                && !self.xray_service.is_running()
            {
                let err_detail = self
                    .logger
                    .last_error(LogSource::Xray)
                    .unwrap_or_else(|| "Процесс Xray неожиданно завершился".to_string());
                self.logger.push(LogSource::System, &err_detail);

                if self.try_failover() {
                    return;
                }

                self.stop_vpn_async(self.settings.vpn.kill_switch);
                if !self.settings.vpn.kill_switch {
                    self.show_toast(
                        err_detail,
                        true,
                        Some(("Журнал", ToastAction::OpenTab(NavTab::Logs))),
                    );
                }
            }
        }
    }

    fn auto_save(&mut self) {
        if self.last_save.elapsed() > Duration::from_secs(4) {
            self.last_save = Instant::now();
            if let Ok(s_json) = serde_json::to_string_pretty(&self.settings) {
                if s_json != self.last_saved_settings_json {
                    match ConfigManager::save_settings(&self.settings) {
                        Ok(()) => self.last_saved_settings_json = s_json,
                        Err(error) => self.logger.push(
                            LogSource::System,
                            &format!("Ошибка сохранения настроек: {}", error),
                        ),
                    }
                }
            }
            if let Ok(p_json) = serde_json::to_string_pretty(&self.profiles) {
                if p_json != self.last_saved_profiles_json {
                    match ConfigManager::save_profiles(&self.profiles) {
                        Ok(()) => self.last_saved_profiles_json = p_json,
                        Err(error) => self.logger.push(
                            LogSource::System,
                            &format!("Ошибка сохранения серверов: {}", error),
                        ),
                    }
                }
            }
        }
    }
}

impl eframe::App for CheburNetApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame_count += 1;

        let window_repair = ctx.input(|input| window_recovery_size(input.viewport()));
        if let Some(size) = window_repair {
            if self
                .last_window_repair
                .is_none_or(|last| last.elapsed() >= Duration::from_secs(1))
            {
                self.last_window_repair = Some(Instant::now());
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            }
        } else {
            self.last_window_repair = None;
        }

        if let Ok(target_tab) = std::env::var("CHEBURNET_SCREENSHOT") {
            ctx.input(|i| {
                for event in &i.raw.events {
                    if let egui::Event::Screenshot { image, .. } = event {
                        let (w, h) = (image.width(), image.height());
                        let mut pixels = Vec::with_capacity(w * h * 4);
                        for color in &image.pixels {
                            pixels.push(color.r());
                            pixels.push(color.g());
                            pixels.push(color.b());
                            pixels.push(color.a());
                        }
                        if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, pixels) {
                            let path = std::env::var("CHEBURNET_SCREENSHOT_PATH")
                                .unwrap_or_else(|_| "screenshot_app.png".to_string());
                            let _ = buf.save(&path);
                            if target_tab != "interactive" {
                                std::process::exit(0);
                            }
                        }
                    }
                }
            });

            match target_tab.as_str() {
                "dashboard" => self.active_tab = NavTab::Dashboard,
                "servers" => self.active_tab = NavTab::Servers,
                "zapret" => self.active_tab = NavTab::Zapret,
                "routing" => self.active_tab = NavTab::Routing,
                "logs" => self.active_tab = NavTab::Logs,
                "settings" => self.active_tab = NavTab::Settings,
                _ => {}
            }
            if target_tab == "interactive"
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F12))
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            } else if self.frame_count >= 3 && target_tab != "interactive" {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            if target_tab != "interactive" {
                ctx.request_repaint();
            }
        }

        self.process_bg_events();
        self.poll_runtime();
        self.auto_save();
        // Keep status and background results fresh without an idle render loop.
        ctx.request_repaint_after(Duration::from_millis(if ctx.input(|i| i.focused) {
            500
        } else {
            1500
        }));

        if !ctx.wants_keyboard_input()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter))
        {
            self.toggle_connection();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::I)) {
            self.active_tab = NavTab::Servers;
            self.show_import_modal = true;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.show_import_modal = false;
            self.qr_modal = None;
            self.renaming_profile_id = None;
            self.renaming_sub_idx = None;
            self.toast = None;
        }

        if self.connection_state == ConnectionState::Connecting
            || self.connection_state == ConnectionState::Disconnecting
            || self.is_pinging
            || self.is_downloading_xray
            || self.is_downloading_zapret
            || self.is_updating_sub
            || self.is_testing_zapret
            || self.is_checking_services
            || self.is_toggling_zapret
            || self.is_checking_ip
        {
            ctx.request_repaint_after(Duration::from_millis(if ctx.input(|i| i.focused) {
                16
            } else {
                250
            }));
        }

        let elapsed_secs = self.connection_start.map(|t| t.elapsed().as_secs());

        // Left Navigation Bar
        egui::SidePanel::left("nav_panel")
            .resizable(false)
            .exact_width(58.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(self.theme.bg)
                    .stroke(Stroke::NONE)
                    .inner_margin(Margin::symmetric(6, 12)),
            )
            .show(ctx, |ui| {
                ui.painter().vline(
                    ui.max_rect().right() + 5.0,
                    ui.max_rect().y_range(),
                    Stroke::new(1.0_f32, self.theme.border),
                );
                ui.vertical_centered(|ui| {
                    let (brand_rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                    ui.painter()
                        .rect_filled(brand_rect, CornerRadius::same(10), self.theme.accent);
                    ui.painter().rect_stroke(
                        brand_rect,
                        CornerRadius::same(10),
                        Stroke::new(1.0_f32, self.theme.accent),
                        eframe::egui::StrokeKind::Middle,
                    );
                    DrawIcons::bolt(
                        ui.painter(),
                        brand_rect.center(),
                        17.0,
                        self.theme.text_main,
                    );

                    ui.add_space(14.0);

                    nav_vector_button(
                        ui,
                        &self.theme,
                        &mut self.active_tab,
                        NavTab::Dashboard,
                        DrawIcons::home,
                        "Главная",
                    );
                    ui.add_space(6.0);
                    nav_vector_button(
                        ui,
                        &self.theme,
                        &mut self.active_tab,
                        NavTab::Servers,
                        DrawIcons::globe,
                        "Серверы",
                    );
                    ui.add_space(6.0);
                    nav_vector_button(
                        ui,
                        &self.theme,
                        &mut self.active_tab,
                        NavTab::Zapret,
                        DrawIcons::shield,
                        "Zapret",
                    );
                    ui.add_space(6.0);
                    nav_vector_button(
                        ui,
                        &self.theme,
                        &mut self.active_tab,
                        NavTab::Routing,
                        DrawIcons::routing,
                        "Маршрутизация",
                    );
                    ui.add_space(6.0);
                    nav_vector_button(
                        ui,
                        &self.theme,
                        &mut self.active_tab,
                        NavTab::Logs,
                        DrawIcons::logs,
                        "Журнал",
                    );
                    ui.add_space(6.0);
                    nav_vector_button(
                        ui,
                        &self.theme,
                        &mut self.active_tab,
                        NavTab::Settings,
                        DrawIcons::gear,
                        "Настройки",
                    );

                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                .size(9.5)
                                .color(self.theme.text_dim),
                        );
                    });
                });
            });

        // Main Content Area
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(self.theme.bg)
                    .inner_margin(Margin::same(20)),
            )
            .show(ctx, |ui| match self.active_tab {
                NavTab::Dashboard => {
                    let selected_profile = self
                        .profiles
                        .iter()
                        .find(|p| p.id == self.settings.selected_profile_id);
                    let mut connect_triggered = false;
                    let mut unlock_kill_switch = false;
                    let mut server_clicked = false;
                    let mut zapret_triggered = false;
                    let mut copied_ip: Option<String> = None;
                    let mut refresh_ip = false;
                    let mut check_services = false;

                    let busy_msg = if self.is_downloading_xray {
                        Some(self.xray_dl_msg.as_str())
                    } else {
                        None
                    };
                    let has_err = self.toast.as_ref().map(|t| t.is_error).unwrap_or(false);

                    DashboardView::show(
                        ui,
                        &self.theme,
                        &self.connection_state,
                        selected_profile,
                        self.cached_zapret_running,
                        self.is_toggling_zapret
                            || self.is_testing_zapret
                            || self.is_downloading_zapret,
                        &self.settings.zapret.selected_script,
                        elapsed_secs,
                        self.rx_speed_bps,
                        self.tx_speed_bps,
                        self.external_ip.as_ref(),
                        self.is_checking_ip,
                        self.detected_xray.is_some(),
                        self.kill_switch_active,
                        busy_msg,
                        has_err,
                        &mut self.settings.service_checks,
                        &self.service_states,
                        self.is_checking_services,
                        &mut self.show_add_service,
                        &mut self.new_service_input,
                        || connect_triggered = true,
                        || unlock_kill_switch = true,
                        || server_clicked = true,
                        || zapret_triggered = true,
                        |ip| copied_ip = Some(ip),
                        || refresh_ip = true,
                        || check_services = true,
                    );

                    if connect_triggered {
                        self.toggle_connection();
                    }
                    if unlock_kill_switch {
                        disable_kill_switch_firewall();
                        self.kill_switch_active = false;
                        self.show_toast("Блокировка Kill Switch снята", false, None);
                    }
                    if server_clicked {
                        self.active_tab = NavTab::Servers;
                    }
                    if zapret_triggered {
                        self.toggle_zapret_async();
                    }
                    if let Some(ip) = copied_ip {
                        copy_to_clipboard(&ip);
                        self.show_toast(format!("IP {} скопирован", ip), false, None);
                    }
                    if refresh_ip {
                        self.check_external_ip_async();
                    }
                    if check_services {
                        self.check_services_async();
                    }
                }
                NavTab::Servers => {
                    let mut ping_all_requested = false;
                    let mut pick_fastest_requested = false;
                    let mut add_sub_req: Option<(Option<String>, String)> = None;
                    let mut update_sub_url: Option<String> = None;
                    let mut selected_server_changed: Option<String> = None;
                    let mut edit_routing_id: Option<String> = None;
                    let mut copied_link = false;

                    ServersView::show(
                        ui,
                        &self.theme,
                        &mut self.profiles,
                        &mut self.settings.subscriptions,
                        &mut self.settings.selected_profile_id,
                        &mut self.server_search,
                        &mut self.show_import_modal,
                        &mut self.import_name_input,
                        &mut self.import_text_input,
                        &mut self.import_status_msg,
                        &mut self.renaming_profile_id,
                        &mut self.renaming_sub_idx,
                        &mut self.rename_buffer,
                        &mut self.qr_modal,
                        self.is_pinging,
                        &self.pending_ping_ids,
                        &self.failed_ping_ids,
                        self.is_updating_sub,
                        || ping_all_requested = true,
                        || pick_fastest_requested = true,
                        |name, url| add_sub_req = Some((name, url)),
                        |url| update_sub_url = Some(url),
                        |id| selected_server_changed = Some(id),
                        |id| edit_routing_id = Some(id),
                        || copied_link = true,
                    );

                    if ping_all_requested {
                        self.ping_all_servers();
                    }
                    if pick_fastest_requested {
                        self.select_fastest_server();
                    }
                    if let Some((name, url)) = add_sub_req {
                        self.fetch_subscription_async(name, url);
                    }
                    if let Some(url) = update_sub_url {
                        if let Some(sub) = self.settings.subscriptions.iter().find(|s| s.url == url)
                        {
                            let name = Some(sub.name.clone());
                            self.fetch_subscription_async(name, url);
                        }
                    }
                    if let Some(id) = selected_server_changed {
                        self.failed_connection_ids.clear();
                        if id.is_empty() && self.connection_state != ConnectionState::Disconnected {
                            self.disconnect_async();
                        } else if matches!(
                            self.connection_state,
                            ConnectionState::Connected | ConnectionState::Connecting
                        ) {
                            self.logger
                                .push(LogSource::System, "Выбран новый сервер, переподключаюсь...");
                            self.connect_async();
                        }
                    }
                    if let Some(id) = edit_routing_id {
                        self.routing_target_profile_id = Some(id);
                        self.active_tab = NavTab::Routing;
                    }
                    if copied_link {
                        self.show_toast("Ссылка скопирована в буфер", false, None);
                    }
                }
                NavTab::Zapret => {
                    let previous_script = self.settings.zapret.selected_script.clone();
                    let mut zapret_triggered = false;
                    let mut dl_zapret = false;
                    let mut upd_ipset = false;
                    let mut upd_hosts = false;
                    let mut test_all = false;
                    let mut stop_test = false;
                    let mut opts_changed = false;
                    let mut new_dir: Option<String> = None;
                    let mut copied = false;
                    let mut list_modified = false;

                    ZapretView::show(
                        ui,
                        &self.theme,
                        &mut self.settings.zapret,
                        &self.available_scripts,
                        self.cached_zapret_running,
                        self.is_downloading_zapret,
                        self.is_testing_zapret,
                        &self.zapret_test_progress,
                        &self.zapret_test_results,
                        &mut self.zapret_list_tab,
                        &mut self.new_zapret_domain,
                        || zapret_triggered = true,
                        || dl_zapret = true,
                        || upd_ipset = true,
                        || upd_hosts = true,
                        || test_all = true,
                        || stop_test = true,
                        || opts_changed = true,
                        |dir| new_dir = Some(dir),
                        || copied = true,
                        || list_modified = true,
                    );

                    if zapret_triggered {
                        self.toggle_zapret_async();
                    }
                    if dl_zapret {
                        self.start_download_zapret();
                    }
                    if upd_ipset {
                        let dir = PathBuf::from(&self.settings.zapret.install_dir);
                        let tx = self.bg_tx.clone();
                        std::thread::spawn(move || {
                            let res = CoreDownloader::update_ipset(&dir).map_err(|e| e.to_string());
                            let _ = tx.send(BgEvent::IpsetDone(res));
                        });
                    }
                    if upd_hosts {
                        let tx = self.bg_tx.clone();
                        std::thread::spawn(move || {
                            let res = CoreDownloader::update_hosts().map_err(|e| e.to_string());
                            let _ = tx.send(BgEvent::HostsDone(res));
                        });
                    }
                    if test_all {
                        self.start_zapret_test_all();
                    }
                    if stop_test {
                        self.zapret_test_cancel.store(true, Ordering::Relaxed);
                    }
                    if opts_changed && !self.settings.zapret.install_dir.is_empty() {
                        let root = PathBuf::from(&self.settings.zapret.install_dir);
                        ZapretService::apply_options(
                            &root,
                            &self.settings.zapret.game_filter,
                            self.settings.zapret.ipset_filter,
                        );
                    }
                    if (opts_changed
                        || list_modified
                        || self.settings.zapret.selected_script != previous_script)
                        && self.cached_zapret_running
                        && !self.is_toggling_zapret
                    {
                        self.restart_zapret_after_stop = true;
                        self.toggle_zapret_async();
                    }
                    if let Some(dir) = new_dir {
                        self.set_zapret_directory(dir);
                    }
                    if copied {
                        self.show_toast("Путь скопирован в буфер", false, None);
                    }
                    if list_modified
                        && matches!(
                            self.connection_state,
                            ConnectionState::Connected | ConnectionState::Connecting
                        )
                        && (self.cached_zapret_running
                            || self.connection_state == ConnectionState::Connecting)
                    {
                        self.logger.push(
                            LogSource::System,
                            "Списки Zapret обновлены, обновляю правила VPN...",
                        );
                        self.connect_async();
                    }
                }
                NavTab::Routing => {
                    let prev_global =
                        serde_json::to_string(&self.settings.routing).unwrap_or_default();
                    let prev_active_custom = self
                        .profiles
                        .iter()
                        .find(|p| p.id == self.settings.selected_profile_id)
                        .and_then(|p| p.custom_routing.as_ref())
                        .and_then(|cr| serde_json::to_string(cr).ok());

                    let selected_source = self
                        .profiles
                        .iter()
                        .find(|p| p.id == self.settings.selected_profile_id)
                        .map(|p| p.source.clone())
                        .unwrap_or_default();
                    let active_happ_routing = self
                        .settings
                        .subscriptions
                        .iter()
                        .find(|s| s.name == selected_source)
                        .and_then(|s| s.happ_routing.clone());

                    RoutingView::show(
                        ui,
                        &self.theme,
                        &mut self.settings.routing,
                        &mut self.profiles,
                        &self.settings.selected_profile_id,
                        &mut self.routing_target_profile_id,
                        active_happ_routing.as_ref(),
                        &mut self.domain_tab,
                        &mut self.new_domain_input,
                        &mut self.new_app_input,
                    );

                    let new_global =
                        serde_json::to_string(&self.settings.routing).unwrap_or_default();
                    let new_active_custom = self
                        .profiles
                        .iter()
                        .find(|p| p.id == self.settings.selected_profile_id)
                        .and_then(|p| p.custom_routing.as_ref())
                        .and_then(|cr| serde_json::to_string(cr).ok());

                    if (new_global != prev_global || new_active_custom != prev_active_custom)
                        && matches!(
                            self.connection_state,
                            ConnectionState::Connected | ConnectionState::Connecting
                        )
                    {
                        self.logger.push(
                            LogSource::System,
                            "Правила маршрутизации изменены, применяю...",
                        );
                        self.connect_async();
                    }
                }
                NavTab::Logs => {
                    let ver = self.logger.version();
                    if ver != self.cached_log_version {
                        self.cached_log_entries = self.logger.entries();
                        self.cached_log_version = ver;
                    }
                    let mut copied = false;
                    let mut cleared = false;
                    LogsView::show(
                        ui,
                        &self.theme,
                        &self.cached_log_entries,
                        &mut self.log_filter,
                        |_| copied = true,
                        || cleared = true,
                    );
                    if copied {
                        self.show_toast("Журнал скопирован в буфер", false, None);
                    }
                    if cleared {
                        self.logger.clear();
                        self.cached_log_entries.clear();
                        self.cached_log_version = self.logger.version();
                        self.show_toast("Журнал очищен", false, None);
                    }
                }
                NavTab::Settings => {
                    let previous_network = (
                        self.settings.vpn.tun_mode,
                        self.settings.vpn.dns_protection,
                        self.settings.vpn.kill_switch,
                        self.settings.xray_binary_path.clone(),
                    );
                    let mut dl_xray = false;
                    let mut picked_xray: Option<String> = None;
                    let mut picked_zp: Option<String> = None;
                    let mut copied = false;
                    let det_xray = self
                        .detected_xray
                        .as_ref()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_default();

                    SettingsView::show(
                        ui,
                        &self.theme,
                        &mut self.settings,
                        &det_xray,
                        &self.xray_version,
                        self.is_downloading_xray,
                        &self.xray_dl_msg,
                        || dl_xray = true,
                        |p| picked_xray = Some(p),
                        |d| picked_zp = Some(d),
                        || copied = true,
                    );
                    if dl_xray {
                        self.start_download_xray(false);
                    }
                    if let Some(p) = picked_xray {
                        self.settings.xray_binary_path = p;
                        self.refresh_xray_detection();
                    }
                    if let Some(d) = picked_zp {
                        self.set_zapret_directory(d);
                    }
                    if copied {
                        self.show_toast("Путь скопирован в буфер", false, None);
                    }
                    let current_network = (
                        self.settings.vpn.tun_mode,
                        self.settings.vpn.dns_protection,
                        self.settings.vpn.kill_switch,
                        self.settings.xray_binary_path.clone(),
                    );
                    if previous_network.2 && !self.settings.vpn.kill_switch {
                        disable_kill_switch_firewall();
                        self.kill_switch_active = false;
                    }
                    if current_network != previous_network
                        && matches!(
                            self.connection_state,
                            ConnectionState::Connected | ConnectionState::Connecting
                        )
                    {
                        self.connect_async();
                    }
                }
            });

        // Floating Toast Overlay (never squashed into a thin colored line!)
        let mut dismiss_toast = false;
        let mut toast_act: Option<ToastAction> = None;
        if let Some(ref t) = self.toast {
            let screen = ctx.screen_rect();
            let toast_w = (screen.width() - 96.0).min(420.0).max(200.0);
            egui::Area::new(egui::Id::new("floating_toast_area"))
                .order(egui::Order::Foreground)
                .fixed_pos(Pos2::new(
                    screen.center().x - toast_w * 0.5 + 28.0,
                    screen.bottom() - 48.0,
                ))
                .show(ctx, |ui| {
                    ui.set_width(toast_w);
                    let (dis, act) = draw_toast_banner(
                        ui,
                        &self.theme,
                        &t.message,
                        t.is_error,
                        t.action_label.as_deref(),
                    );
                    if dis {
                        dismiss_toast = true;
                    }
                    if act {
                        toast_act = t.action;
                    }
                });
        }
        if dismiss_toast {
            self.toast = None;
        }
        if let Some(act) = toast_act {
            self.toast = None;
            match act {
                ToastAction::OpenTab(tab) => self.active_tab = tab,
            }
        }
    }

    fn on_exit(&mut self) {
        self.shutting_down.store(true, Ordering::Relaxed);
        self.connection_cancel.store(true, Ordering::Relaxed);
        self.zapret_test_cancel.store(true, Ordering::Relaxed);
        let _operation = self.lifecycle_lock.lock().unwrap();
        // Ensure VPN, Xray, System Proxy, Kill Switch, and Zapret/winws.exe are completely shut down on exit
        self.xray_service.stop();
        let _ = SystemProxy::disable();
        disable_kill_switch_firewall();
        self.zapret_service.stop();
        let _ = ConfigManager::save_settings(&self.settings);
        let _ = ConfigManager::save_profiles(&self.profiles);
    }
}

fn window_recovery_size(viewport: &egui::ViewportInfo) -> Option<Vec2> {
    if viewport.minimized == Some(true)
        || viewport.maximized == Some(true)
        || viewport.fullscreen == Some(true)
    {
        return None;
    }
    let current = viewport.inner_rect?.size();
    let minimum = Vec2::from(CheburNetApp::MIN_WINDOW_SIZE);
    let mut target = Vec2::from(CheburNetApp::DEFAULT_WINDOW_SIZE);
    if let Some(monitor) = viewport.monitor_size {
        if monitor.is_finite() && monitor.x > 0.0 && monitor.y > 0.0 {
            target = target.min((monitor - Vec2::splat(48.0)).max(minimum));
        }
    }
    // DPI transitions can round a valid size down by a fraction of a point.
    (current.x + 1.0 < minimum.x || current.y + 1.0 < minimum.y).then_some(target)
}

fn nav_vector_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    current: &mut NavTab,
    target: NavTab,
    draw_fn: fn(&egui::Painter, egui::Pos2, f32, egui::Color32),
    tooltip: &str,
) {
    let is_active = *current == target;
    let size = Vec2::splat(42.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), tooltip)
    });
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let id = ui.make_persistent_id(("nav_btn", tooltip));
    let hover_t = ui.ctx().animate_bool_with_time(
        id.with("h"),
        response.hovered() || response.has_focus(),
        0.16,
    );
    let press_t =
        ui.ctx()
            .animate_bool_with_time(id.with("p"), response.is_pointer_button_down_on(), 0.06);
    let active_t = ui
        .ctx()
        .animate_bool_with_time(id.with("a"), is_active, 0.15);

    let draw_rect = rect.translate(Vec2::new(0.0, press_t * 1.0));
    let painter = ui.painter();

    let bg = lerp_color(
        lerp_color(Color32::TRANSPARENT, theme.surface, hover_t),
        theme.surface_hover,
        active_t,
    );
    if bg.a() > 2 {
        painter.rect_filled(draw_rect, CornerRadius::same(9), bg);
    }

    if active_t > 0.05 {
        let bar_h = (draw_rect.height() - 14.0) * active_t;
        let bar = Rect::from_center_size(
            Pos2::new(draw_rect.left() + 1.5, draw_rect.center().y),
            Vec2::new(3.0, bar_h),
        );
        painter.rect_filled(bar, CornerRadius::same(2), theme.accent);
    }

    let color = lerp_color(
        lerp_color(theme.text_dim, theme.text_main, hover_t),
        theme.accent,
        active_t,
    );

    draw_fn(painter, draw_rect.center(), 19.0 - press_t * 0.9, color);

    if response.on_hover_text(tooltip).clicked() {
        *current = target;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repairs_a_tiny_restored_window_without_unminimizing_it() {
        let mut window = egui::ViewportInfo {
            inner_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(16.0, 30.0))),
            minimized: Some(false),
            monitor_size: Some(Vec2::new(1024.0, 700.0)),
            ..Default::default()
        };
        assert_eq!(window_recovery_size(&window), Some(Vec2::new(560.0, 652.0)));
        window.minimized = Some(true);
        assert_eq!(window_recovery_size(&window), None);
        window.minimized = Some(false);
        window.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(469.5, 600.0)));
        assert_eq!(window_recovery_size(&window), None);
        window.inner_rect = None;
        assert_eq!(window_recovery_size(&window), None);
    }

    #[test]
    fn model_changes_preserve_latest_selection_and_ignore_stale_results() {
        let _environment = crate::core::config::TEST_ENV_LOCK.lock().unwrap();
        let home = std::env::temp_dir().join(format!("cheburnet-state-{}", uuid::Uuid::new_v4()));
        let previous_home = std::env::var_os("CHEBURNET_HOME");
        let previous_screenshot = std::env::var_os("CHEBURNET_SCREENSHOT");
        std::fs::create_dir_all(&home).unwrap();
        std::env::set_var("CHEBURNET_HOME", &home);
        std::env::set_var("CHEBURNET_SCREENSHOT", "interactive");
        let mut app = CheburNetApp::new(&egui::Context::default());
        let old = crate::core::parser::LinkParser::parse("hy2://demo@old.example:443#Old").unwrap();
        let latest =
            crate::core::parser::LinkParser::parse("hy2://demo@new.example:443#New").unwrap();
        let latest_id = latest.id.clone();
        app.profiles = vec![old, latest];
        app.settings.selected_profile_id = latest_id.clone();
        app.settings.vpn.auto_failover = true;
        app.connection_state = ConnectionState::Connecting;
        // Keep the test offline while the client waits for an engine download.
        app.is_downloading_xray = true;
        app.connect_async();
        assert!(app.reconnect_pending);
        app.bg_tx
            .send(BgEvent::ConnectDone(
                app.session_id,
                Err("old attempt failed".into()),
            ))
            .unwrap();
        app.process_bg_events();
        assert_eq!(app.settings.selected_profile_id, latest_id);
        assert_eq!(app.connection_state, ConnectionState::Connecting);
        assert!(app.failed_connection_ids.is_empty());
        assert!(!app.reconnect_pending);

        let stale_session = app.session_id;
        app.session_id += 1;
        app.connection_state = ConnectionState::Disconnected;
        app.bg_tx
            .send(BgEvent::ConnectDone(
                stale_session,
                Ok(ConnectInfo {
                    uses_tun: false,
                    http_port: 1,
                    socks_port: 2,
                    zapret_running: false,
                }),
            ))
            .unwrap();
        app.process_bg_events();
        assert_eq!(app.connection_state, ConnectionState::Disconnected);
        app.failed_connection_ids.insert(latest_id);
        app.connection_state = ConnectionState::Connected;
        app.connection_start = Some(Instant::now() - Duration::from_secs(61));
        app.last_status_poll = Instant::now();
        app.poll_runtime();
        assert!(app.failed_connection_ids.is_empty());
        app.connection_state = ConnectionState::Disconnected;
        let folder = home.join("zapret");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("general.bat"), "").unwrap();
        std::fs::write(folder.join("general (ALT).bat"), "").unwrap();
        app.settings.zapret.selected_script = "old/general (ALT).bat".into();
        app.set_zapret_directory(folder.to_string_lossy().into_owned());
        assert!(app
            .settings
            .zapret
            .selected_script
            .ends_with("general (ALT).bat"));
        let empty_folder = home.join("empty");
        std::fs::create_dir_all(&empty_folder).unwrap();
        app.set_zapret_directory(empty_folder.to_string_lossy().into_owned());
        assert!(app.settings.zapret.selected_script.is_empty());
        drop(app);
        for (key, value) in [
            ("CHEBURNET_HOME", previous_home),
            ("CHEBURNET_SCREENSHOT", previous_screenshot),
        ] {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
        std::fs::remove_dir_all(home).unwrap();
    }
}
