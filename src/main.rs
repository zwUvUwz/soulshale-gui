#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use egui::Vec2;

use soulshale_gui::headless::run_headless;
use soulshale_gui::server::broker::run_broker_from_spec;
use soulshale_gui::server::process::default_working_dir;
use soulshale_gui::ui::app::SoulshaleApp;
use soulshale_gui::ui::theme::{apply_palette, build_app_icon, install_system_fonts, Palette};
use soulshale_gui::{has_desktop_environment, resolve_server_binary};

#[derive(Parser, Debug)]
#[command(
    name = "soulshale-gui",
    version,
    about = "Cross-platform native Rust GUI & headless CLI launcher for Soulshale"
)]
struct Args {
    /// Force headless CLI pass-through mode (same idea as Paper/Vanilla --nogui)
    #[arg(long)]
    nogui: bool,

    /// Working directory of the Soulshale server (defaults to current directory)
    #[arg(long, short = 'd')]
    dir: Option<PathBuf>,

    /// Explicit path to the soulshale executable
    #[arg(long, short = 's')]
    server: Option<PathBuf>,

    /// Automatically start the Soulshale server when the GUI opens
    #[arg(long)]
    autostart: bool,

    /// Initial tab to open (overview, console, players, plugins, worlds, config)
    #[arg(long)]
    tab: Option<String>,

    /// Override UI language (en, vi)
    #[arg(long)]
    lang: Option<String>,

    /// Override UI theme (dark, light)
    #[arg(long)]
    theme: Option<String>,

    /// Internal detached broker mode keeping server pipes alive across GUI restarts
    #[arg(long, hide = true)]
    broker: bool,

    /// Internal path to the JSON launch spec file for `--broker`
    #[arg(long, hide = true)]
    broker_spec: Option<PathBuf>,

    /// Extra arguments forwarded to Soulshale in headless mode
    #[arg(last = true)]
    server_args: Vec<String>,
}

fn main() -> ExitCode {
    let args = Args::parse();
    if args.broker {
        let Some(spec_path) = args.broker_spec.as_deref() else {
            eprintln!("[SoulshaleBroker] Missing --broker-spec <path>");
            return ExitCode::FAILURE;
        };
        return run_broker_from_spec(spec_path);
    }
    let working_dir = args.dir.unwrap_or_else(default_working_dir);
    let server_bin = resolve_server_binary(args.server.as_deref(), &working_dir);

    if args.nogui || !has_desktop_environment() {
        if !args.nogui {
            eprintln!(
                "[SoulshaleGUI] No desktop display detected; falling back to headless CLI mode."
            );
        }
        return run_headless(&server_bin, &working_dir, &args.server_args);
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Soulshale Control")
            .with_icon(build_app_icon())
            .with_inner_size(Vec2::new(1200.0, 780.0))
            .with_min_inner_size(Vec2::new(900.0, 600.0)),
        ..Default::default()
    };

    let wd_for_gui = working_dir.clone();
    let bin_for_gui = server_bin.clone();
    let autostart = args.autostart;
    let init_tab = args.tab.clone();
    let init_lang = args.lang.clone();
    let init_theme = args.theme.clone();

    match eframe::run_native(
        "Soulshale Control",
        options,
        Box::new(move |cc| {
            install_system_fonts(&cc.egui_ctx);
            let mut app = SoulshaleApp::new(wd_for_gui, bin_for_gui, autostart);
            if let Some(tab) = init_tab.as_deref() {
                app.active_tab = match tab.to_ascii_lowercase().as_str() {
                    "console" => soulshale_gui::ui::app::ActiveTab::Console,
                    "players" => soulshale_gui::ui::app::ActiveTab::Players,
                    "plugins" => soulshale_gui::ui::app::ActiveTab::Plugins,
                    "worlds" => soulshale_gui::ui::app::ActiveTab::Worlds,
                    "config" | "configuration" => soulshale_gui::ui::app::ActiveTab::Config,
                    _ => soulshale_gui::ui::app::ActiveTab::Overview,
                };
            }
            if let Some(lang) = init_lang.as_deref() {
                app.set_language(lang);
            }
            if let Some(theme) = init_theme.as_deref() {
                let dark = !theme.eq_ignore_ascii_case("light");
                app.launch_cfg.dark_mode = dark;
                app.saved_launch_cfg.dark_mode = dark;
            }
            apply_palette(&cc.egui_ctx, Palette::for_mode(app.launch_cfg.dark_mode));
            Ok(Box::new(app))
        }),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!(
                "[SoulshaleGUI] Failed to initialize native GUI ({err}); falling back to headless CLI mode."
            );
            run_headless(&server_bin, &working_dir, &args.server_args)
        }
    }
}
