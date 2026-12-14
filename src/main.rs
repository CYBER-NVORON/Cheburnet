#![windows_subsystem = "windows"]

use cheburnet::app::CheburNetApp;
use cheburnet::core::config::ConfigManager;
#[cfg(windows)]
use cheburnet::core::system::{apply_dark_window_theme, defer_paint_during_window_move};
use eframe::{egui, egui_wgpu};
#[cfg(windows)]
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

fn main() -> eframe::Result<()> {
    let is_screenshot = std::env::var("CHEBURNET_SCREENSHOT").is_ok();
    let _instance = if is_screenshot {
        None
    } else {
        match cheburnet::core::system::SingleInstance::acquire() {
            Ok(Some(instance)) => Some(instance),
            Ok(None) => return Ok(()),
            Err(error) => return Err(eframe::Error::AppCreation(Box::new(error))),
        }
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(CheburNetApp::DEFAULT_WINDOW_SIZE)
        .with_min_inner_size(CheburNetApp::MIN_WINDOW_SIZE)
        .with_title("CheburNet")
        .with_decorations(true);

    let icon_bytes = include_bytes!("../assets/cheburnet.png");
    if let Ok(img) = image::load_from_memory(icon_bytes) {
        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();
        let icon_data = egui::IconData {
            rgba: rgba.into_raw(),
            width,
            height,
        };
        viewport = viewport.with_icon(icon_data);
    }

    let mut setup = egui_wgpu::WgpuSetupCreateNew::default();
    setup.instance_descriptor.backends = wgpu::Backends::DX12;
    setup
        .instance_descriptor
        .backend_options
        .dx12
        .shader_compiler = wgpu::Dx12Compiler::Fxc;
    // A hardware device can disappear when the laptop switches graphics modes.
    setup.native_adapter_selector = Some(std::sync::Arc::new(|adapters, surface| {
        adapters
            .iter()
            .find(|adapter| {
                adapter.get_info().device_type == wgpu::DeviceType::Cpu
                    && surface.is_none_or(|surface| adapter.is_surface_supported(surface))
            })
            .cloned()
            .ok_or_else(|| "Microsoft WARP software adapter is unavailable".into())
    }));
    let options = eframe::NativeOptions {
        viewport,
        wgpu_options: egui_wgpu::WgpuConfiguration {
            wgpu_setup: setup.into(),
            on_surface_error: std::sync::Arc::new(|error| match error {
                wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated => {
                    egui_wgpu::SurfaceErrorAction::RecreateSurface
                }
                _ => egui_wgpu::SurfaceErrorAction::SkipFrame,
            }),
            ..Default::default()
        },
        ..Default::default()
    };

    let result = eframe::run_native(
        "CheburNet",
        options,
        Box::new(|cc| {
            #[cfg(windows)]
            if let Ok(handle) = cc.window_handle() {
                if let RawWindowHandle::Win32(handle) = handle.as_raw() {
                    let hwnd = handle.hwnd.get() as _;
                    apply_dark_window_theme(hwnd);
                    defer_paint_during_window_move(hwnd);
                }
            }
            Ok(Box::new(CheburNetApp::new(&cc.egui_ctx)))
        }),
    );
    if let Err(error) = &result {
        let log_dir = ConfigManager::logs_dir();
        let _ = std::fs::create_dir_all(&log_dir).and_then(|()| {
            std::fs::write(log_dir.join("window-error.log"), format!("{error:#}\n"))
        });
    }
    result
}
