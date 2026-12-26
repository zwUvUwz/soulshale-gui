use std::fs;

use soulshale_gui::config::plugins::{
    parse_plugin_yml_meta, read_parked_disabled_plugins, scan_plugins, toggle_plugin, PluginKind,
};
use soulshale_gui::config::properties::{PropValidationError, ServerProperties};
use soulshale_gui::config::runtime::{
    adoptium_api_url, discover_java_runtimes, load_recent_folders_from, parse_java_major,
    push_recent_folder, save_recent_folders_to, strip_windows_verbatim, JdkSource, LaunchConfig,
    MAX_RECENT_FOLDERS,
};
use soulshale_gui::config::toml_cfg::SoulshaleToml;
use soulshale_gui::config::worlds::{create_world_backup, restore_world_backup};
use soulshale_gui::server::ansi::{detect_log_level, parse_ansi_spans, LogLevel, LogLine};
use soulshale_gui::server::log_parser::{parse_log_event, LogEvent};
use soulshale_gui::ui::tab_console::BASE_COMMANDS;
use soulshale_gui::ui::tab_worlds::{format_native_pregen_start, format_start_command, ChunkForgeUiState};

#[test]
fn ansi_parser_strips_codes_and_extracts_colors() {
    let raw = "\x1b[32mINFO\x1b[0m \x1b[1;31mERROR\x1b[0m plain";
    let spans = parse_ansi_spans(raw);
    let plain: String = spans.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(plain, "INFO ERROR plain");
    assert!(spans[0].color.is_some());
    assert!(spans[2].bold);
    assert!(spans[2].color.is_some());

    // Minecraft legacy §a / §c colors
    let mc = parse_ansi_spans("§aAxShulkers§f, §cLightCleaner");
    let mc_plain: String = mc.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(mc_plain, "AxShulkers, LightCleaner");
    assert!(mc.len() >= 3);

    // Structured plain log syntax highlighting produces distinct timestamp/level/plugin/body spans
    let hl = LogLine::from_raw(
        "[20:45:46] [Server thread/INFO]: [MyWorldsStandalone] Enabling MyWorldsStandalone v1.0.0"
            .into(),
    );
    assert!(hl.spans.len() >= 4);
    assert_eq!(
        hl.plain,
        "[20:45:46] [Server thread/INFO]: [MyWorldsStandalone] Enabling MyWorldsStandalone v1.0.0"
    );
}

#[test]
fn log_level_detection_covers_soulshale_and_bukkit_formats() {
    assert_eq!(
        detect_log_level("2026-12-23T11:00:00Z  INFO soulshale: Listening on 0.0.0.0:25586"),
        LogLevel::Info
    );
    assert_eq!(
        detect_log_level("[18:20:01 WARN]: [CMI] Example warning"),
        LogLevel::Warn
    );
    assert_eq!(
        detect_log_level("2026-12-23T11:00:00Z ERROR openbukkit: Failed to load"),
        LogLevel::Error
    );
    let line = LogLine::from_raw("\x1b[33m[WARN] Low memory\x1b[0m".to_string());
    assert_eq!(line.level, LogLevel::Warn);
    assert_eq!(line.plain, "[WARN] Low memory");
}

#[test]
fn log_parser_tracks_ready_and_players() {
    assert_eq!(
        parse_log_event("2026-12-23T11:00:00Z INFO Listening on 0.0.0.0:25586"),
        Some(LogEvent::ServerReady)
    );
    assert_eq!(
        parse_log_event("[18:00:01 INFO]: Done (1.234s)! For help, type \"help\""),
        Some(LogEvent::ServerReady)
    );
    assert_eq!(
        parse_log_event("[18:01:00 INFO]: Alex joined the game"),
        Some(LogEvent::PlayerJoined {
            name: "Alex".into(),
            ip: None,
            uuid: None
        })
    );
    assert_eq!(
        parse_log_event("[19:09:28] [soulshale-net/INFO]: Steve (00000000-0000-0000-0000-000000000001) logged in from 127.0.0.1:54199"),
        Some(LogEvent::PlayerJoined {
            name: "Steve".into(),
            ip: Some("127.0.0.1:54199".into()),
            uuid: Some("00000000-0000-0000-0000-000000000001".into())
        })
    );
    assert_eq!(
        parse_log_event("[19:09:28] [Server thread/INFO]: Steve[127.0.0.1:54199] logged in with entity id 1 at (7.5, -60, 1.5)"),
        Some(LogEvent::PlayerJoined {
            name: "Steve".into(),
            ip: Some("127.0.0.1:54199".into()),
            uuid: None
        })
    );
    assert_eq!(
        parse_log_event("[18:05:00 INFO]: Alex left the game"),
        Some(LogEvent::PlayerLeft("Alex".into()))
    );
    assert_eq!(
        parse_log_event("[19:12:00] [Server thread/INFO]: Steve lost connection: Disconnected"),
        Some(LogEvent::PlayerLeft("Steve".into()))
    );
    assert_eq!(
        parse_log_event("A new Soulshale version is available: 0.1.0-beta.37 (Minecraft 26.4.1). You are running 0.1.0-beta.36."),
        Some(LogEvent::UpdateAvailable("0.1.0-beta.37 (Minecraft 26.4.1)".into()))
    );
    assert_eq!(
        parse_log_event("[18:50:29] [Server thread/INFO]: Found 73 Paper/Spigot plugin(s) (CMI.jar)."),
        Some(LogEvent::OpenBukkitFound(73))
    );
    assert_eq!(
        parse_log_event("[18:51:07] [Server thread/INFO]: [MyWorldsStandalone] Enabling MyWorldsStandalone v1.0.0"),
        Some(LogEvent::JavaPluginEnabled("MyWorldsStandalone".into()))
    );
    assert_eq!(
        parse_log_event("[20:42:27] [Server thread/INFO]: [AxTrade] Disabling AxTrade v1.28.2"),
        Some(LogEvent::JavaPluginDisabled("AxTrade".into()))
    );
    assert_eq!(
        parse_log_event("[18:54:54] [Server thread/INFO]: Enabled plugin hello 1.0.0"),
        Some(LogEvent::RustPluginEnabled("hello".into()))
    );
    assert_eq!(
        parse_log_event("There are 2 of a max of 20 players online: Alice, Bob"),
        Some(LogEvent::PlayerListSnapshot(vec![
            "Alice".into(),
            "Bob".into()
        ]))
    );
    assert_eq!(
        parse_log_event("[18:55:07] [Server thread/INFO]: System chat: TPS from last 5s, 1m, 5m: 20.00, 19.99, 19.99"),
        Some(LogEvent::TpsSample {
            tps_5s: 20.0,
            tps_1m: 19.99,
            tps_5m: 19.99,
        })
    );
    assert_eq!(
        parse_log_event("[20:36:20] [Plugin thread/INFO]: TPS: 20.0 19.8 19.5 19.9 20.0"),
        Some(LogEvent::TpsSample {
            tps_5s: 20.0,
            tps_1m: 19.8,
            tps_5m: 19.5,
        })
    );
}

#[test]
fn server_properties_round_trip_preserves_comments() {
    let sample = "#Minecraft server properties\nserver-port=25586\nmotd=Old MOTD\nonline-mode=false\n";
    let mut props = ServerProperties::parse(sample);
    assert_eq!(props.get("server-port"), Some("25586"));
    assert!(!props.get_bool("online-mode", true));

    props.set("motd", "New Soulshale MOTD");
    props.set("pvp", "true");
    let out = props.serialize();
    assert!(out.contains("#Minecraft server properties"));
    assert!(out.contains("motd=New Soulshale MOTD"));
    assert!(out.contains("pvp=true"));
    assert!(out.contains("server-port=25586"));
}

#[test]
fn soulshale_toml_preserves_comments_and_updates_fields() {
    let sample = "# Header comment\nprofile = \"balanced\"\n\n[performance.budget]\n# memory comment\n#memory = 0\n";
    let mut cfg = SoulshaleToml::parse(sample.to_string()).expect("valid toml");
    assert_eq!(cfg.profile, "balanced");

    cfg.profile = "performance".to_string();
    cfg.budget_memory = "2048".to_string();
    cfg.sync_fields_to_raw().expect("sync ok");

    assert!(cfg.raw.contains("# Header comment"));
    assert!(cfg.raw.contains("profile = \"performance\""));
    assert!(cfg.raw.contains("memory = 2048"));
    assert!(SoulshaleToml::validate_raw(&cfg.raw).is_ok());
}

#[test]
fn plugin_scanner_detects_java_rust_wasm_and_toggles_cleanly() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let plugins_dir = tmp.path();

    // Java plugin
    fs::write(plugins_dir.join("MyWorldsStandalone-1.0.0.jar"), b"fakejar").unwrap();
    // Disabled Java plugin
    fs::write(plugins_dir.join("OldPlugin.jar.disabled"), b"old").unwrap();
    // Native Rust plugin
    let rust_dir = plugins_dir.join("hello");
    fs::create_dir_all(&rust_dir).unwrap();
    fs::write(rust_dir.join("plugin.toml"), b"name = \"hello\"\n").unwrap();
    fs::write(rust_dir.join("hello.dll"), b"12345678").unwrap();
    // WASM plugin inside plugins/wasm/
    let wasm_dir = plugins_dir.join("wasm");
    fs::create_dir_all(&wasm_dir).unwrap();
    fs::write(wasm_dir.join("demo.wasm"), b"wasmbytes").unwrap();

    let mut found = scan_plugins(plugins_dir);
    assert_eq!(found.len(), 4);
    assert!(found
        .iter()
        .any(|p| p.name == "MyWorldsStandalone-1.0.0" && p.kind == PluginKind::Java && p.enabled));
    assert!(found
        .iter()
        .any(|p| p.name == "OldPlugin" && p.kind == PluginKind::Java && !p.enabled));
    assert!(found
        .iter()
        .any(|p| p.name == "hello" && p.kind == PluginKind::RustNative && p.enabled));
    assert!(found
        .iter()
        .any(|p| p.name == "demo" && p.kind == PluginKind::Wasm && p.enabled));

    // Toggle Java plugin off and back on
    let java_entry = found
        .iter_mut()
        .find(|p| p.name == "MyWorldsStandalone-1.0.0")
        .unwrap();
    toggle_plugin(java_entry).expect("disable ok");
    assert!(!java_entry.enabled);
    assert!(plugins_dir
        .join("MyWorldsStandalone-1.0.0.jar.disabled")
        .is_file());

    toggle_plugin(java_entry).expect("re-enable ok");
    assert!(java_entry.enabled);
    assert!(plugins_dir.join("MyWorldsStandalone-1.0.0.jar").is_file());

    // Exact plugin.yml / paper-plugin.yml parser + parked disabled-plugins.txt
    let (name, ver) = parse_plugin_yml_meta(
        "name: NBTAPI\nversion: '2.15.7'\ncommands:\n  name: ignored_nested\n",
    )
    .expect("meta parsed");
    assert_eq!(name, "NBTAPI");
    assert_eq!(ver.as_deref(), Some("2.15.7"));

    let ob_dir = plugins_dir.join("openbukkit");
    fs::create_dir_all(&ob_dir).unwrap();
    fs::write(ob_dir.join("disabled-plugins.txt"), "AxTrade\n# comment\nFancyGlow\n").unwrap();
    let parked = read_parked_disabled_plugins(plugins_dir);
    assert!(parked.contains("axtrade"));
    assert!(parked.contains("fancyglow"));
    assert_eq!(parked.len(), 2);
}

#[test]
fn jdk_version_parser_and_launch_config_roundtrip() {
    assert_eq!(parse_java_major("25.0.3"), Some(25));
    assert_eq!(parse_java_major("21.0.2"), Some(21));
    assert_eq!(parse_java_major("1.8.0_412"), Some(8));

    let tmp = tempfile::tempdir().expect("tempdir");
    let cfg_path = tmp.path().join("soulshale-gui.toml");
    let cfg = LaunchConfig {
        java_home: r"C:\Program Files\Eclipse Adoptium\jdk-25.0.3.9-hotspot".into(),
        accept_eula: true,
        auto_restart_on_crash: true,
        extra_args: "--foo".into(),
        show_charts: false,
        dark_mode: false,
        language: "vi".into(),
    };
    cfg.save(&cfg_path).expect("save ok");
    let loaded = LaunchConfig::load(&cfg_path);
    assert_eq!(loaded.java_home, cfg.java_home);
    assert!(loaded.auto_restart_on_crash);
    assert_eq!(loaded.extra_args, "--foo");
    assert!(!loaded.show_charts);
    assert!(!loaded.dark_mode);
    assert_eq!(loaded.language, "vi");

    // Adoptium API v3 official URL check
    let url = adoptium_api_url(25).expect("supported os/arch");
    assert!(url.starts_with("https://api.adoptium.net/v3/assets/latest/25/hotspot?"));
    assert!(url.contains("image_type=jre"));
    assert!(url.contains("vendor=eclipse"));

    // Managed runtime inside plugins/openbukkit/runtime/ takes top priority
    let managed = tmp.path().join("plugins").join("openbukkit").join("runtime");
    fs::create_dir_all(managed.join("bin")).unwrap();
    let java_bin = if cfg!(windows) { "java.exe" } else { "java" };
    fs::write(managed.join("bin").join(java_bin), b"stub").unwrap();
    fs::write(managed.join("release"), b"JAVA_VERSION=\"25.0.3\"\n").unwrap();

    let runtimes = discover_java_runtimes(tmp.path());
    assert!(!runtimes.is_empty());
    assert_eq!(runtimes[0].source, JdkSource::OpenBukkitManaged);
    assert_eq!(runtimes[0].major_version, 25);

    // Regression: NO discovered runtime path may carry the Windows `\\?\` verbatim prefix
    // (which crashes HotSpot JVM in classLoader.cpp with "jimage file name is null").
    for rt in &runtimes {
        assert!(
            !rt.path.to_string_lossy().starts_with(r"\\?\"),
            "Found forbidden \\\\?\\ prefix in {:?}",
            rt.path
        );
    }
    #[cfg(windows)]
    {
        let stripped = strip_windows_verbatim(std::path::PathBuf::from(
            r"\\?\C:\Program Files\Eclipse Adoptium\jdk-25.0.3.9-hotspot",
        ));
        assert_eq!(
            stripped.to_string_lossy(),
            r"C:\Program Files\Eclipse Adoptium\jdk-25.0.3.9-hotspot"
        );
    }
    let _ = strip_windows_verbatim;
}

#[test]
fn server_properties_validation_catches_bad_values() {
    let mut props = ServerProperties::parse(
        "server-port=25565\nrcon.port=25575\nmax-players=50\nview-distance=12\nsimulation-distance=8\nlevel-name=world\n",
    );
    assert!(props.validate().is_empty());

    props.set("server-port", "0");
    props.set("rcon.port", "70000");
    props.set("max-players", "0");
    props.set("view-distance", "1");
    props.set("simulation-distance", "64");
    props.set("level-name", "   ");

    let errs = props.validate();
    assert!(errs.contains(&("server-port", PropValidationError::InvalidPort)));
    assert!(errs.contains(&("rcon.port", PropValidationError::InvalidPort)));
    assert!(errs.contains(&("max-players", PropValidationError::InvalidPositiveInt)));
    assert!(errs.contains(&("view-distance", PropValidationError::InvalidDistance)));
    assert!(errs.contains(&("simulation-distance", PropValidationError::InvalidDistance)));
    assert!(errs.contains(&("level-name", PropValidationError::EmptyValue)));
}

#[test]
fn recent_folders_dedup_and_cap() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let prefs_path = tmp.path().join("prefs.toml");
    let mut list = Vec::new();
    for i in 0..12 {
        push_recent_folder(&mut list, &tmp.path().join(format!("srv_{i}")));
    }
    assert_eq!(list.len(), MAX_RECENT_FOLDERS);
    // Re-adding an existing entry moves it to front without duplicating
    let dup = tmp.path().join("srv_6");
    push_recent_folder(&mut list, &dup);
    assert_eq!(list.len(), MAX_RECENT_FOLDERS);
    assert_eq!(list[0], dup);

    save_recent_folders_to(&prefs_path, &list).expect("save prefs");
    let loaded = load_recent_folders_from(&prefs_path);
    assert_eq!(loaded, list);
}

#[test]
fn console_autocomplete_uses_soulshale_native_commands() {
    let cmds: Vec<&str> = BASE_COMMANDS.iter().map(|(c, _)| *c).collect();
    assert!(cmds.contains(&"as "));
    assert!(cmds.contains(&"wm "));
    assert!(cmds.contains(&"pc "));
    assert!(cmds.contains(&"soulshale pregen "));
    assert!(cmds.contains(&"cf "));
    assert!(!cmds.contains(&"cmi "));
    assert!(!cmds.contains(&"mw "));
    assert!(!cmds.contains(&"chunky "));

    let st = ChunkForgeUiState::default();
    let cf_cmds = format_start_command(&st);
    assert!(cf_cmds.iter().all(|c| c.starts_with("cf ")));
    let native_cmds = format_native_pregen_start(&st);
    assert_eq!(
        native_cmds,
        vec![
            "soulshale pregen start minecraft:overworld center 0 0 radius 1000 blocks shape square",
            "soulshale pregen confirm"
        ]
    );
}

#[test]
fn backup_create_and_restore_round_trip() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let world_dir = tmp.path().join("testworld");
    fs::create_dir_all(&world_dir).unwrap();
    fs::write(world_dir.join("level.dat"), b"original_state").unwrap();

    let archive = create_world_backup(tmp.path(), "testworld").expect("backup ok");
    assert!(archive.is_file());

    // Mutate world on disk
    fs::write(world_dir.join("level.dat"), b"corrupted_state").unwrap();

    // Restore from archive — moves current world to safety backup and restores original
    let safety = restore_world_backup(tmp.path(), &archive, "testworld").expect("restore ok");
    assert!(safety.is_some());
    assert!(safety.unwrap().join("level.dat").is_file());
    assert_eq!(
        fs::read(world_dir.join("level.dat")).unwrap(),
        b"original_state"
    );
}
