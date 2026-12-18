#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod config;
mod downloader;
mod theme;

#[cfg(target_os = "windows")]
use config::check_windows_runtime_deps;
use config::{
    append_launcher_log, detect_amd_gpu, launcher_log_path, open_path_in_os, open_url_in_os,
    EngineBackend, GpuSummary, MainTab, SettingsSub, SvicideConfig, VramProfile,
};
use eframe::egui::{self, Color32, Margin, RichText, Stroke};
use std::{
    env,
    fs::{self, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ExitStatus},
    sync::{
        mpsc::{self, Receiver},
        Arc, Mutex,
    },
    thread,
};

struct LauncherApp {
    cfg: SvicideConfig,
    last_saved: SvicideConfig,
    gpu: GpuSummary,
    tab: MainTab,
    sub: SettingsSub,
    status: String,
    console_out: String,
    child: Option<Child>,
    log_rx: Option<Receiver<String>>,
    active_runtime_log: Option<PathBuf>,
    downloader: downloader::DownloaderController,
    missing_reqs: Vec<downloader::MissingRequirement>,
}

impl Default for LauncherApp {
    fn default() -> Self {
        let cfg = SvicideConfig::load();
        let missing_reqs = downloader::check_missing_requirements(Path::new(cfg.svicide_runtime_dir.trim()));
        let last_saved = cfg.clone();
        let gpu = detect_amd_gpu();
        let intro = format!(
            "[sVIcide 1.0.0] GPU: {} | F10 = Menú gráfico | F9 = FPS | F2 = sVIcide Menu | Runtime: {} | Log: {}\n",
            gpu.label,
            cfg.svicide_runtime_dir,
            launcher_log_path().display()
        );
        append_launcher_log(intro.trim_end());
        Self {
            cfg,
            last_saved,
            gpu,
            tab: MainTab::Jugar,
            sub: SettingsSub::Pantalla,
            status: "sVIcide 1.0.0 listo para jugar".into(),
            console_out: intro,
            child: None,
            log_rx: None,
            active_runtime_log: None,
            downloader: downloader::DownloaderController::new(),
            missing_reqs,
        }
    }
}

fn format_exit_status(status: ExitStatus) -> (String, Option<&'static str>) {
    #[cfg(target_os = "windows")]
    {
        if let Some(code) = status.code() {
            let u = code as u32;
            let hint = match u {
                0xC000_0135 => Some("STATUS_DLL_NOT_FOUND: falta una DLL (generalmente Visual C++ Redistributable x64: MSVCP140/VCRUNTIME140/VCRUNTIME140_1, o DLLs de D3D12/fsr/SDL3)."),
                0xC000_007B => Some("STATUS_INVALID_IMAGE_FORMAT: DLL corrupta o incompatible x86/x64."),
                0xC000_0005 => Some("STATUS_ACCESS_VIOLATION: fallo de memoria o del controlador GPU."),
                0xC000_0409 => Some("STATUS_STACK_BUFFER_OVERRUN: cierre abrupto interno (fail-fast)."),
                0xC000_0142 => Some("STATUS_DLL_INIT_FAILED: falló la inicialización de una DLL."),
                0xC000_013A => Some("STATUS_CONTROL_C_EXIT: interrumpido por Ctrl+C o cierre de consola."),
                _ => None,
            };
            return (format!("código {code} (0x{u:08X})"), hint);
        }
    }
    (format!("{status}"), None)
}

#[cfg(target_os = "windows")]
fn show_windows_error_popup(title: &str, body: &str) {
    let _ = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(title)
        .set_description(body)
        .show();
}

impl LauncherApp {
    fn log_msg(&mut self, msg: impl AsRef<str>) {
        let line = msg.as_ref();
        self.status = line.to_string();
        self.console_out.push_str(&format!("{line}\n"));
        append_launcher_log(line);
    }

    fn install_d3dcompiler(&mut self) {
        let rt_dir = PathBuf::from(self.cfg.svicide_runtime_dir.trim());
        #[cfg(target_os = "windows")]
        {
            let missing = check_windows_runtime_deps(&rt_dir);
            if missing.is_empty() {
                self.log_msg("[+] Runtime, DLLs (D3D12/FSR/SDL3/d3dcompiler_47) y Visual C++ x64 verificados OK.");
            } else {
                let body = format!("Faltan dependencias en Windows:\n- {}", missing.join("\n- "));
                self.log_msg(format!("[!] {body}"));
                show_windows_error_popup("sVIcide — Dependencias faltantes", &body);
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            use std::process::Command;
            let setup_sh = rt_dir.join("linux/setup.sh");
            if !setup_sh.is_file() {
                self.log_msg(format!("[!] No se encontró {}", setup_sh.display()));
                return;
            }
            self.log_msg("[+] Instalando d3dcompiler_47.dll (Microsoft Windows SDK x64)...");
            let cmd_str = format!(
                "nix-shell -p curl cabextract python3 --run \"bash '{}' --install-compiler\"",
                setup_sh.display()
            );
            match Command::new("bash").args(["-c", &cmd_str]).output() {
                Ok(out) => {
                    let s = String::from_utf8_lossy(&out.stdout);
                    let e = String::from_utf8_lossy(&out.stderr);
                    if !s.trim().is_empty() {
                        self.console_out.push_str(&s);
                    }
                    if !e.trim().is_empty() {
                        self.console_out.push_str(&e);
                    }
                    if out.status.success() {
                        self.log_msg("[+] d3dcompiler_47.dll verificado e instalado.");
                    } else {
                        self.log_msg("[!] Revisar salida en Console al instalar d3dcompiler_47.dll.");
                    }
                }
                Err(err) => self.log_msg(format!("[!] Error ejecutando setup.sh: {err}")),
            }
        }
    }

    fn run_action(&mut self, prepare_shaders: bool) {
        self.cfg.save();
        self.last_saved = self.cfg.clone();
        match self.cfg.build_command_with_log(prepare_shaders) {
            Ok((mut cmd, cmd_desc, runtime_log)) => {
                self.log_msg(format!("[CMD] {cmd_desc}"));
                self.log_msg(format!("[LOG] Motor: {}", runtime_log.display()));
                match cmd.spawn() {
                    Ok(mut ch) => {
                        let pipe_path = PathBuf::from(format!("{}.pipe.log", runtime_log.display()));
                        let pipe_file = Arc::new(Mutex::new(
                            OpenOptions::new().create(true).append(true).open(&pipe_path).ok(),
                        ));
                        let (tx, rx) = mpsc::channel::<String>();
                        if let Some(out) = ch.stdout.take() {
                            let tx_out = tx.clone();
                            let pf = Arc::clone(&pipe_file);
                            thread::spawn(move || {
                                for line in BufReader::new(out).lines().map_while(Result::ok) {
                                    if let Ok(mut guard) = pf.lock() {
                                        if let Some(f) = guard.as_mut() {
                                            let _ = writeln!(f, "[OUT] {line}");
                                            let _ = f.flush();
                                        }
                                    }
                                    append_launcher_log(&format!("[OUT] {line}"));
                                    let _ = tx_out.send(line);
                                }
                            });
                        }
                        if let Some(err) = ch.stderr.take() {
                            let tx_err = tx;
                            let pf = Arc::clone(&pipe_file);
                            thread::spawn(move || {
                                for line in BufReader::new(err).lines().map_while(Result::ok) {
                                    if let Ok(mut guard) = pf.lock() {
                                        if let Some(f) = guard.as_mut() {
                                            let _ = writeln!(f, "[ERR] {line}");
                                            let _ = f.flush();
                                        }
                                    }
                                    append_launcher_log(&format!("[ERR] {line}"));
                                    let _ = tx_err.send(line);
                                }
                            });
                        }
                        self.log_rx = Some(rx);
                        self.active_runtime_log = Some(runtime_log);
                        self.child = Some(ch);
                        let engine_lbl = match self.cfg.backend {
                            EngineBackend::SvicideRuntime => "sVIcide 1.0.0",
                            EngineBackend::OrigLarp => "larp.exe (Base)",
                            EngineBackend::SvicideHybrid => "sVIcide Local",
                        };
                        let msg = if prepare_shaders {
                            format!("[+] Preparando shaders y pipelines ({engine_lbl})...")
                        } else {
                            format!("[+] Ejecutando juego ({engine_lbl})...")
                        };
                        self.log_msg(msg);
                    }
                    Err(e) => {
                        let msg = format!(
                            "Error al lanzar proceso: {e}\nLog: {}",
                            launcher_log_path().display()
                        );
                        self.log_msg(format!("[!] {msg}"));
                        #[cfg(target_os = "windows")]
                        show_windows_error_popup("sVIcide — Error al lanzar proceso", &msg);
                    }
                }
            }
            Err(e) => {
                self.log_msg(format!("[!] {e}"));
                #[cfg(target_os = "windows")]
                {
                    let body = format!("{e}\n\nLog: {}", launcher_log_path().display());
                    show_windows_error_popup("sVIcide — No se pudo iniciar", &body);
                }
            }
        }
    }

    fn drain_log_rx(&mut self) -> bool {
        let mut got_lines = false;
        if let Some(rx) = &self.log_rx {
            while let Ok(line) = rx.try_recv() {
                self.console_out.push_str(&line);
                self.console_out.push('\n');
                got_lines = true;
            }
        }
        if got_lines && self.console_out.len() > 64_000 {
            let mut cut = self.console_out.len() - 48_000;
            while !self.console_out.is_char_boundary(cut) {
                cut += 1;
            }
            self.console_out.drain(..cut);
        }
        got_lines
    }

    fn poll_process(&mut self, ctx: &egui::Context) {
        if self.drain_log_rx() {
            ctx.request_repaint();
        }

        let mut exited: Option<(String, bool, Option<&'static str>)> = None;
        if let Some(ch) = &mut self.child {
            match ch.try_wait() {
                Ok(Some(status)) => {
                    let (desc, hint) = format_exit_status(status);
                    let msg = match hint {
                        Some(h) => format!("[+] Proceso finalizado ({desc}). {h}"),
                        None => format!("[+] Proceso finalizado ({desc})."),
                    };
                    exited = Some((msg, !status.success(), hint));
                }
                Ok(None) => ctx.request_repaint(),
                Err(e) => exited = Some((format!("[!] Error supervisando proceso: {e}"), true, None)),
            }
        }
        if let Some((msg, failed, _hint)) = exited {
            self.drain_log_rx();
            self.child = None;
            let rt_log = self.active_runtime_log.clone();
            self.log_msg(&msg);
            if failed {
                #[cfg(target_os = "windows")]
                {
                    let tail: Vec<&str> = self.console_out.lines().rev().take(12).collect();
                    let tail_txt: String = tail.into_iter().rev().collect::<Vec<_>>().join("\n");
                    let rt_info = rt_log
                        .as_ref()
                        .map(|p| format!("\nLog motor: {}\nSalida stdout/stderr: {}.pipe.log", p.display(), p.display()))
                        .unwrap_or_default();
                    let body = format!(
                        "{msg}\nLog launcher: {}{rt_info}\n\nÚltimas líneas:\n{tail_txt}",
                        launcher_log_path().display()
                    );
                    show_windows_error_popup("sVIcide — Proceso terminado con error", &body);
                }
                let _ = rt_log;
            }
            ctx.request_repaint();
        }
    }

    fn open_target(&mut self, path: &Path) {
        match open_path_in_os(path) {
            Ok(_) => self.log_msg(format!("[+] Abierto: {}", path.display())),
            Err(e) => self.log_msg(format!("[!] {e}")),
        }
    }

    fn draw_sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("svicide_nav")
            .exact_width(224.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(theme::BG_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, theme::LINE))
                    .inner_margin(Margin::same(14.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("sVIcide").strong().size(26.0).color(theme::TEXT_HI));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        theme::status_chip(ui, "v1.0.0", theme::ORANGE);
                    });
                });
                egui::Frame::none()
                    .fill(theme::ORANGE)
                    .rounding(egui::Rounding::same(4.0))
                    .inner_margin(Margin::symmetric(7.0, 2.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("sVIcide · 5U1C1D3")
                                .strong()
                                .size(9.5)
                                .color(theme::TEXT_HI),
                        );
                    });
                ui.add_space(18.0);

                let compiler_missing = (!PathBuf::from(self.cfg.svicide_runtime_dir.trim())
                    .join("d3dcompiler_47.dll")
                    .is_file()) as usize;
                let mod_count = self.cfg.total_modified();

                let nav = [
                    (MainTab::Jugar, "▶", "Play", 0),
                    (MainTab::Ajustes, "⚙", "Settings", mod_count),
                    (MainTab::Mods, "📦", "Shaders & Mods", compiler_missing),
                    (MainTab::Sistema, "🛡", "PC Setup", 0),
                    (MainTab::Registros, "🖥", "Console", 0),
                ];

                for (t, icon, lbl, badge_n) in nav {
                    let active = self.tab == t;
                    let fill = if active { theme::BG_CTRL } else { Color32::TRANSPARENT };
                    let stroke = if active {
                        Stroke::new(1.0_f32, theme::BLOOD_EDGE)
                    } else {
                        Stroke::NONE
                    };
                    let fg = if active { theme::TEXT_HI } else { theme::TEXT_LO };
                    let resp = egui::Frame::none()
                        .fill(fill)
                        .stroke(stroke)
                        .rounding(egui::Rounding::same(6.0))
                        .inner_margin(Margin::symmetric(10.0, 9.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(icon).size(12.5).color(if active { theme::BLOOD_EDGE } else { fg }));
                                ui.add_space(6.0);
                                ui.label(RichText::new(lbl).strong().size(13.0).color(fg));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    theme::pill_badge(ui, badge_n);
                                });
                            });
                        });
                    if ui
                        .interact(resp.response.rect, ui.make_persistent_id(lbl), egui::Sense::click())
                        .clicked()
                    {
                        self.tab = t;
                    }
                    ui.add_space(3.0);
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("v1.0.0").size(11.5).color(theme::TEXT_LO));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("Auto GPU").size(11.0).color(theme::BLOOD_EDGE))
                                        .fill(theme::BG_CTRL),
                                )
                                .on_hover_text("Ajustar automáticamente según tu GPU AMD")
                                .clicked()
                            {
                                if self.gpu.vram_mb > 17_408 {
                                    self.cfg.apply_amd_16gb_recommended();
                                    self.cfg.vram_profile = VramProfile::Unlimited;
                                } else if self.gpu.vram_mb > 9_216 {
                                    self.cfg.apply_amd_16gb_recommended();
                                } else {
                                    self.cfg.apply_amd_8gb_balanced();
                                }
                                self.log_msg(format!("[+] Ajustado para {}.", self.gpu.label));
                            }
                        });
                    });
                    ui.add_space(8.0);
                    if ui
                        .add_sized(
                            [196.0, 36.0],
                            egui::Button::new(RichText::new("sVIcide · Ko-fi").strong().size(12.0).color(Color32::WHITE))
                                .fill(theme::ORANGE)
                                .stroke(Stroke::new(1.0_f32, theme::BLOOD_EDGE)),
                        )
                        .on_hover_text("https://ko-fi.com/suicidio")
                        .clicked()
                    {
                        match open_url_in_os("https://ko-fi.com/suicidio") {
                            Ok(()) => self.log_msg("[+] Abriendo https://ko-fi.com/suicidio"),
                            Err(e) => self.log_msg(format!("[!] {e}")),
                        }
                    }
                });
            });
    }

    fn draw_bottom_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("svicide_footer")
            .exact_height(52.0)
            .frame(
                egui::Frame::none()
                    .fill(theme::BG_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, theme::LINE))
                    .inner_margin(Margin::symmetric(18.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let dot_color = if self.child.is_some() {
                        theme::CYAN
                    } else if self.cfg.game_exe_exists() {
                        theme::GREEN
                    } else {
                        theme::ORANGE
                    };
                    ui.painter().circle_filled(
                        egui::pos2(ui.cursor().left() + 5.0, ui.cursor().center().y),
                        4.5,
                        dot_color,
                    );
                    ui.add_space(14.0);
                    ui.label(RichText::new(&self.status).size(12.5).color(theme::TEXT_HI));

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let running = self.child.is_some();
                        let (lbl, bg, fg) = if running {
                            ("■  Stop", theme::RED, Color32::WHITE)
                        } else {
                            ("▶  Play", theme::ORANGE, Color32::WHITE)
                        };
                        if ui
                            .add_sized(
                                [104.0, 32.0],
                                egui::Button::new(RichText::new(lbl).strong().size(13.0).color(fg))
                                    .fill(bg)
                                    .stroke(Stroke::new(1.0_f32, theme::BLOOD_EDGE)),
                            )
                            .clicked()
                        {
                            if let Some(mut ch) = self.child.take() {
                                let _ = ch.kill();
                                self.log_msg("[+] Proceso detenido.");
                            } else {
                                self.run_action(false);
                            }
                        }
                        ui.add_space(10.0);
                        if ui
                            .add_sized(
                                [146.0, 32.0],
                                egui::Button::new(RichText::new("⚙  Prepare Shaders").size(12.0).color(theme::TEXT_HI))
                                    .fill(theme::BG_CTRL),
                            )
                            .clicked()
                        {
                            self.run_action(true);
                        }
                    });
                });
            });
    }

    fn draw_play(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            theme::card_frame().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("GRAND THEFT AUTO VI · sVIcide 1.0.0").strong().size(21.0).color(theme::TEXT_HI));
                        ui.add_space(8.0);
                        if self.cfg.game_exe_exists() {
                            theme::status_chip(ui, "EXE LISTO", theme::GREEN);
                        } else {
                            theme::status_chip(ui, "FALTA EXE", theme::RED);
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("{} · En juego: F10 (Settings), F9 (FPS), F2 (sVIcide Menu).", self.gpu.label))
                            .size(12.0)
                            .color(theme::TEXT_LO),
                    );
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        let rt_ok = self.cfg.svicide_exe_path().is_file();
                        theme::status_chip(
                            ui,
                            if rt_ok { "sVIcide: LISTO" } else { "sVIcide: NO HALLADO" },
                            if rt_ok { theme::GREEN } else { theme::RED },
                        );
                        theme::status_chip(
                            ui,
                            &format!("FSR {}: {}", self.cfg.fsr_version, self.cfg.upscaler_mode.to_uppercase()),
                            theme::TEXT_HI,
                        );
                        theme::status_chip(
                            ui,
                            &format!("FG: {} ({})", self.cfg.frame_generation.to_uppercase(), self.cfg.frame_generator.to_uppercase()),
                            theme::BLOOD_EDGE,
                        );
                        theme::status_chip(
                            ui,
                            &format!("RT: {}", self.cfg.ray_tracing.to_uppercase()),
                            theme::TEXT_HI,
                        );
                    });
                });
            });

            ui.add_space(12.0);

            theme::card_frame().show(ui, |ui| {
                ui.label(RichText::new("PERFILES RÁPIDOS · AMD RADEON (RDNA 2 / 3 / 4)").strong().size(12.0).color(theme::BLOOD_EDGE));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_sized(
                            [205.0, 32.0],
                            egui::Button::new(RichText::new("🎯 AMD 8 GB · Equilibrado").strong().size(12.0)),
                        )
                        .on_hover_text("1080p + FSR 3 Quality + FSR 2X FG + RT Off seguro")
                        .clicked()
                    {
                        self.cfg.apply_amd_8gb_balanced();
                        self.log_msg("[+] Perfil AMD 8 GB aplicado y sincronizado.");
                    }
                    if ui
                        .add_sized(
                            [215.0, 32.0],
                            egui::Button::new(RichText::new("💎 AMD 12–16 GB+ · Ultra").strong().size(12.0)),
                        )
                        .on_hover_text("1440p + FSR Ultra Quality + FSR 2X FG + RT Full")
                        .clicked()
                    {
                        self.cfg.apply_amd_16gb_recommended();
                        self.log_msg("[+] Perfil AMD 12-16 GB+ aplicado.");
                    }
                    if ui
                        .add_sized(
                            [190.0, 32.0],
                            egui::Button::new(RichText::new("⚡ AMD Alto FPS").strong().size(12.0)),
                        )
                        .on_hover_text("Series S + FSR Balanced + FSR 2X FG + RT Off seguro")
                        .clicked()
                    {
                        self.cfg.apply_amd_high_fps();
                        self.log_msg("[+] Perfil AMD Alto FPS aplicado.");
                    }
                });
            });

            ui.add_space(12.0);

            let exe_ok = self.cfg.game_exe_exists();
            theme::option_row(
                ui,
                "Ejecutable del juego (game_scarlett_master.exe)",
                if exe_ok { "Binario localizado" } else { "Selecciona game_scarlett_master.exe" },
                exe_ok,
                None,
                |ui| {
                    if ui.button("Examinar...").clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Executable", &["exe"]).pick_file() {
                            self.cfg.game_exe = p.display().to_string();
                            self.log_msg(format!("[+] Ejecutable seleccionado: {}", self.cfg.game_exe));
                        }
                    }
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.game_exe).desired_width(260.0));
                },
            );

            ui.add_space(6.0);

            theme::option_row(
                ui,
                "Motor sVIcide",
                "Perfil unificado para AMD RDNA con planificador de hilos, menús F9/F10 y acceso rápido a F2.",
                self.cfg.backend != EngineBackend::SvicideRuntime,
                None,
                |ui| {
                    ui.label(RichText::new("sVIcide 1.0.0 Unificado").strong().color(theme::TEXT_HI));
                },
            );

            ui.add_space(6.0);

            theme::option_row(
                ui,
                "Ray Tracing",
                "Prioritario sobre el menú in-game. En RDNA 2/3/4 usar 'Off (Safe)' evita cuelgues de VRAM.",
                self.cfg.ray_tracing != "off",
                None,
                |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                        for (val, lbl) in [
                            ("off", "Off (Safe)"),
                            ("low", "Low"),
                            ("medium", "Medium"),
                            ("high", "High"),
                            ("full", "Full"),
                        ] {
                            ui.selectable_value(&mut self.cfg.ray_tracing, val.into(), lbl);
                        }
                    });
                },
            );

            ui.add_space(6.0);

            theme::option_row(
                ui,
                "Menú F2 (Trainer / Mods)",
                "Habilita el menú nativo en juego (ViceHook.dll + sVIcideMenu.asi) con la tecla F2.",
                !self.cfg.svicide_menu_f2,
                None,
                |ui| theme::toggle_pill(ui, &mut self.cfg.svicide_menu_f2, "Off", "On (F2)"),
            );
        });
    }

    fn draw_settings(&mut self, ui: &mut egui::Ui) {
        let d = SvicideConfig::default();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Settings (sVIcide 1.0.0)").strong().size(26.0).color(theme::TEXT_HI));
                ui.label(
                    RichText::new("Sincronizado 1:1 con settings.ini y parámetros del motor.")
                        .size(12.0)
                        .color(theme::TEXT_LO),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(egui::Button::new(RichText::new("↺ Restablecer pestaña").size(12.0).color(theme::TEXT_HI)))
                    .clicked()
                {
                    self.cfg.reset_sub(self.sub);
                    self.log_msg("[+] Pestaña restablecida.");
                }
            });
        });
        ui.add_space(12.0);

        let sub_tabs = [
            (SettingsSub::Pantalla, "Pantalla"),
            (SettingsSub::Reescalado, "FSR & Frames"),
            (SettingsSub::Calidad, "Calidad & RT"),
            (SettingsSub::Efectos, "Efectos"),
            (SettingsSub::RatonTeclado, "Teclado/Ratón"),
            (SettingsSub::Mando, "Mando"),
            (SettingsSub::JuegoLanzador, "Mods & F2/F9"),
            (SettingsSub::Carpetas, "Rutas"),
            (SettingsSub::Avanzado, "Avanzado"),
        ];

        ui.horizontal_wrapped(|ui| {
            for (s, title) in sub_tabs {
                let active = self.sub == s;
                let count = self.cfg.sub_modified(s);
                let color = if active { theme::BLOOD_EDGE } else { theme::TEXT_LO };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let resp = ui.add(egui::Button::new(RichText::new(title).strong().size(12.5).color(color)).frame(false));
                    if resp.clicked() {
                        self.sub = s;
                    }
                    theme::pill_badge(ui, count);
                    if active {
                        let r = resp.rect;
                        ui.painter().line_segment(
                            [egui::pos2(r.left(), r.bottom() + 3.0), egui::pos2(r.right(), r.bottom() + 3.0)],
                            Stroke::new(2.0_f32, theme::BLOOD_EDGE),
                        );
                    }
                });
                ui.add_space(6.0);
            }
        });

        ui.add_space(6.0);
        ui.painter().line_segment(
            [egui::pos2(ui.min_rect().left(), ui.cursor().top()), egui::pos2(ui.max_rect().right(), ui.cursor().top())],
            Stroke::new(1.0_f32, theme::LINE),
        );
        ui.add_space(6.0);

        egui::ScrollArea::vertical().show(ui, |ui| match self.sub {
            SettingsSub::Pantalla => {
                theme::option_row(ui, "Perfil de Consola (picture_mode)", "Series X o Series S.", self.cfg.console_profile != d.console_profile, None, |ui| {
                    for (val, label) in [("series-x", "Series X"), ("series-s", "Series S")] {
                        let active = self.cfg.console_profile == val;
                        let btn = egui::Button::new(
                            RichText::new(label)
                                .size(11.5)
                                .strong()
                                .color(if active { Color32::WHITE } else { theme::TEXT_LO }),
                        )
                        .fill(if active { theme::ORANGE } else { theme::BG_CTRL })
                        .stroke(Stroke::new(1.0_f32, if active { theme::BLOOD_EDGE } else { theme::LINE }));
                        if ui.add(btn).clicked() {
                            self.cfg.console_profile = val.into();
                        }
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Resolución (resolution)", "Todas las resoluciones soportadas por sVIcide 1.0.0.", self.cfg.resolution != d.resolution, None, |ui| {
                    egui::ComboBox::from_id_salt("res_v1").selected_text(&self.cfg.resolution).show_ui(ui, |ui| {
                        for r in ["1280x720", "1664x936", "1920x1080", "1920x1200", "2560x1080", "2560x1440", "3440x1440", "3840x2160", "5120x1440"] {
                            ui.selectable_value(&mut self.cfg.resolution, r.into(), r);
                        }
                    });
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Ultrawide (21:9 / 32:9)", "Auto, On u Off.", self.cfg.ultrawide != d.ultrawide, None, |ui| {
                    for v in ["default", "auto", "on", "off"] {
                        ui.selectable_value(&mut self.cfg.ultrawide, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Modo de ventana (display_mode)", "Fullscreen, Borderless o Windowed.", self.cfg.display_mode != d.display_mode, None, |ui| {
                    for v in ["fullscreen", "borderless", "windowed"] {
                        ui.selectable_value(&mut self.cfg.display_mode, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "HDR", "Off, On o Always on.", self.cfg.hdr_mode != d.hdr_mode, None, |ui| {
                    for (v, l) in [("off", "Off"), ("on", "On"), ("always", "Always on")] {
                        ui.selectable_value(&mut self.cfg.hdr_mode, v.into(), l);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Límite FPS interno (frame_rate)", "Limitador nativo del juego.", self.cfg.frame_rate != d.frame_rate, None, |ui| {
                    for v in ["unlimited", "60", "40", "30"] {
                        ui.selectable_value(&mut self.cfg.frame_rate, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "V-Sync / Sync Interval", "default, 1, 2, 3 o 4.", self.cfg.sync_interval != d.sync_interval, None, |ui| {
                    for v in ["default", "1", "2", "3", "4"] {
                        ui.selectable_value(&mut self.cfg.sync_interval, v.into(), v);
                    }
                });
            }
            SettingsSub::Reescalado => {
                theme::callout_banner(ui, "AMD FSR + Frame Generation", "En RDNA 3 (RX 7600 XT) se recomienda FSR 3 con Frame Generation 2x para evitar emulación pesada de FSR 4.");
                ui.add_space(6.0);
                theme::option_row(ui, "Upscaler (upscaler)", "fsr u off.", self.cfg.upscaler != d.upscaler, None, |ui| {
                    for v in ["fsr", "off"] {
                        ui.selectable_value(&mut self.cfg.upscaler, v.into(), v.to_uppercase());
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Versión FSR (fsr_version)", "FSR 3 (nativo RDNA 2/3) o FSR 4 (RDNA 4).", self.cfg.fsr_version != d.fsr_version, None, |ui| {
                    for v in ["3.1", "4"] {
                        ui.selectable_value(&mut self.cfg.fsr_version, v.into(), format!("FSR {v}"));
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Modo FSR (upscaler_mode)", "Calidad de reescalado.", self.cfg.upscaler_mode != d.upscaler_mode, None, |ui| {
                    for v in ["ultra quality", "quality", "balanced", "performance", "ultra performance"] {
                        ui.selectable_value(&mut self.cfg.upscaler_mode, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Nitidez FSR (upscaler_sharpening)", "De off a 1.0.", self.cfg.upscaler_sharpening != d.upscaler_sharpening, None, |ui| {
                    for v in ["off", "0.2", "0.4", "0.5", "0.7", "0.8", "1"] {
                        ui.selectable_value(&mut self.cfg.upscaler_sharpening, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Frame Generation (frame_generation)", "off, 2x, 3x o 4x.", self.cfg.frame_generation != d.frame_generation, None, |ui| {
                    for v in ["off", "2x", "3x", "4x"] {
                        ui.selectable_value(&mut self.cfg.frame_generation, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Backend Frame Gen (frame_generator)", "fsr (AMD) o xess.", self.cfg.frame_generator != d.frame_generator, None, |ui| {
                    for v in ["fsr", "xess"] {
                        ui.selectable_value(&mut self.cfg.frame_generator, v.into(), v.to_uppercase());
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "AMD Anti-Lag 2 (antilag2)", "Reduce latencia cuando Frame Generation está activo.", self.cfg.antilag2 != d.antilag2, None, |ui| {
                    for v in ["on", "off", "default"] {
                        ui.selectable_value(&mut self.cfg.antilag2, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "FSR Hudless (fsr_hudless)", "Separa el HUD antes de generar fotogramas.", self.cfg.fsr_hudless != d.fsr_hudless, None, |ui| {
                    for v in ["off", "on"] {
                        ui.selectable_value(&mut self.cfg.fsr_hudless, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "TAA nativo (taa)", "default, 0, 1 o 2.", self.cfg.taa != d.taa, None, |ui| {
                    for v in ["default", "0", "1", "2"] {
                        ui.selectable_value(&mut self.cfg.taa, v.into(), v);
                    }
                });
            }
            SettingsSub::Calidad => {
                theme::option_row(ui, "Presupuesto VRAM", "8 GB (1800/5200 MB seguro), 12-16 GB (6144/11264 MB) o 20 GB+.", self.cfg.vram_profile != d.vram_profile, None, |ui| {
                    ui.radio_value(&mut self.cfg.vram_profile, VramProfile::Vram8Gb, "8 GB");
                    ui.radio_value(&mut self.cfg.vram_profile, VramProfile::Vram12Gb, "12–16 GB");
                    ui.radio_value(&mut self.cfg.vram_profile, VramProfile::Unlimited, "20 GB+");
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Ray Tracing (ray_tracing)", "full, high, medium, low o off.", self.cfg.ray_tracing != d.ray_tracing, None, |ui| {
                    for v in ["off", "low", "medium", "high", "full"] {
                        ui.selectable_value(&mut self.cfg.ray_tracing, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Forzar RT True Off", "Desactiva RT por completo (desactivado por defecto porque puede colgar RDNA 2/3/4).", self.cfg.rt_true_off != d.rt_true_off, None, |ui| {
                    theme::toggle_pill(ui, &mut self.cfg.rt_true_off, "Safe", "True Off")
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Escala LOD global (tex_lod_scale_global)", "default recomendado en 8 GB para evitar corrupción de texturas.", self.cfg.tex_lod_scale_global != d.tex_lod_scale_global, None, |ui| {
                    for v in ["default", "0.75", "1", "1.5", "2", "4"] {
                        ui.selectable_value(&mut self.cfg.tex_lod_scale_global, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Filtrado Anisotrópico (anisotropy)", "16x recomendado.", self.cfg.anisotropy != d.anisotropy, None, |ui| {
                    for v in ["16x", "title", "default"] {
                        ui.selectable_value(&mut self.cfg.anisotropy, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Detalle de texturas (texture_detail)", "default, full, 1 level down o 2 levels down.", self.cfg.texture_detail != d.texture_detail, None, |ui| {
                    for v in ["default", "full", "1 level down", "2 levels down"] {
                        ui.selectable_value(&mut self.cfg.texture_detail, v.into(), v);
                    }
                });
                for (title, val_ref, def_val) in [
                    ("Sombras direccionales (directional_shadow_quality)", &mut self.cfg.directional_shadow_quality, &d.directional_shadow_quality),
                    ("Sombras locales (local_shadow_quality)", &mut self.cfg.local_shadow_quality, &d.local_shadow_quality),
                    ("Reflejos (reflection_quality)", &mut self.cfg.reflection_quality, &d.reflection_quality),
                    ("Iluminación global (global_illumination_quality)", &mut self.cfg.global_illumination_quality, &d.global_illumination_quality),
                    ("Volumétricos (volumetrics_quality)", &mut self.cfg.volumetrics_quality, &d.volumetrics_quality),
                    ("Agua (water_quality)", &mut self.cfg.water_quality, &d.water_quality),
                ] {
                    ui.add_space(5.0);
                    theme::option_row(ui, title, "", val_ref != def_val, None, |ui| {
                        for v in ["default", "low", "medium", "high", "ultra"] {
                            ui.selectable_value(val_ref, v.into(), v);
                        }
                    });
                }
                ui.add_space(5.0);
                theme::option_row(ui, "Async Compute (async_compute_enabled)", "default, on u off.", self.cfg.async_compute_enabled != d.async_compute_enabled, None, |ui| {
                    for v in ["default", "on", "off"] {
                        ui.selectable_value(&mut self.cfg.async_compute_enabled, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Variable Rate Shading (vrs_enabled)", "default, on u off.", self.cfg.vrs_enabled != d.vrs_enabled, None, |ui| {
                    for v in ["default", "on", "off"] {
                        ui.selectable_value(&mut self.cfg.vrs_enabled, v.into(), v);
                    }
                });
            }
            SettingsSub::Efectos => {
                theme::option_row(ui, "Primera Persona (first_person)", "default, on u off.", self.cfg.first_person != d.first_person, None, |ui| {
                    for v in ["default", "on", "off"] {
                        ui.selectable_value(&mut self.cfg.first_person, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Motion Blur (motion_blur)", "off por defecto.", self.cfg.motion_blur != d.motion_blur, None, |ui| {
                    for v in ["off", "on", "default"] {
                        ui.selectable_value(&mut self.cfg.motion_blur, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Exposición (exposure)", "De -1.0 a +1.0.", self.cfg.exposure != d.exposure, None, |ui| {
                    for v in ["-1.0", "-0.5", "-0.25", "0.0", "+0.25", "+0.5", "+1.0"] {
                        ui.selectable_value(&mut self.cfg.exposure, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Gamma (gamma)", "default o 10–25.", self.cfg.gamma != d.gamma, None, |ui| {
                    for v in ["default", "10", "15", "20", "25"] {
                        ui.selectable_value(&mut self.cfg.gamma, v.into(), v);
                    }
                });
            }
            SettingsSub::RatonTeclado => {
                theme::option_row(ui, "Soporte Ratón y Teclado", "Entrada directa PC.", self.cfg.mnk_enabled != d.mnk_enabled, None, |ui| theme::toggle_pill(ui, &mut self.cfg.mnk_enabled, "Off", "On"));
                ui.add_space(5.0);
                theme::option_row(ui, "Apuntado Nativo", "Sin aceleración de stick.", self.cfg.native_aim != d.native_aim, None, |ui| theme::toggle_pill(ui, &mut self.cfg.native_aim, "Off", "On"));
                ui.add_space(5.0);
                theme::option_row(ui, "Sensibilidad de apuntado", "Radianes por cuenta.", (self.cfg.aim_sensitivity - d.aim_sensitivity).abs() > 0.00005, None, |ui| {
                    ui.add(egui::Slider::new(&mut self.cfg.aim_sensitivity, 0.0002..=0.01).logarithmic(true));
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Iconos de botones", "auto, pc, xbox o ps.", self.cfg.prompts != d.prompts, None, |ui| {
                    for v in ["auto", "pc", "xbox", "ps"] {
                        ui.selectable_value(&mut self.cfg.prompts, v.into(), v);
                    }
                });
            }
            SettingsSub::Mando => {
                theme::option_row(ui, "DualSense Gatillos", "Resistencia adaptativa PS5.", self.cfg.ds_triggers != d.ds_triggers, None, |ui| theme::toggle_pill(ui, &mut self.cfg.ds_triggers, "Off", "On"));
                ui.add_space(5.0);
                theme::option_row(ui, "DualSense Háptica", "Vibración avanzada.", self.cfg.ds_haptics != d.ds_haptics, None, |ui| theme::toggle_pill(ui, &mut self.cfg.ds_haptics, "Off", "On"));
                ui.add_space(5.0);
                theme::option_row(ui, "DualSense Barra de Luz", "LED del mando.", self.cfg.ds_lightbar != d.ds_lightbar, None, |ui| theme::toggle_pill(ui, &mut self.cfg.ds_lightbar, "Off", "On"));
            }
            SettingsSub::JuegoLanzador => {
                theme::option_row(ui, "sVIcide Mod Menu (Tecla F2)", "Habilita el menú de mods en juego.", self.cfg.svicide_menu_f2 != d.svicide_menu_f2, None, |ui| {
                    theme::toggle_pill(ui, &mut self.cfg.svicide_menu_f2, "Off", "On (F2)")
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Discord Rich Presence", "Muestra estado del juego en Discord.", self.cfg.discord_presence != d.discord_presence, None, |ui| {
                    theme::toggle_pill(ui, &mut self.cfg.discord_presence, "Off", "On")
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Saltar intro", "Va directo al menú principal.", self.cfg.skip_intro != d.skip_intro, None, |ui| {
                    theme::toggle_pill(ui, &mut self.cfg.skip_intro, "Off", "On")
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Idioma (language)", "es, en, pt-BR, fr, de.", self.cfg.language != d.language, None, |ui| {
                    for v in ["es", "en", "pt-BR", "fr", "de"] {
                        ui.selectable_value(&mut self.cfg.language, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Panel rendimiento F9 (fps_mode)", "off o on al iniciar.", self.cfg.fps_mode != d.fps_mode, None, |ui| {
                    for v in ["off", "on"] {
                        ui.selectable_value(&mut self.cfg.fps_mode, v.into(), v);
                    }
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Escala del panel F10", "Tamaño del menú in-game.", (self.cfg.panel_scale - d.panel_scale).abs() > 0.01, None, |ui| {
                    ui.add(egui::Slider::new(&mut self.cfg.panel_scale, 0.75..=1.75));
                });
            }
            SettingsSub::Carpetas => {
                theme::option_row(ui, "Carpeta sVIcide 1.0.0", "Contiene el ejecutable principal, build-info.json, linux/ y mods/.", self.cfg.svicide_runtime_dir != d.svicide_runtime_dir, None, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.svicide_runtime_dir).desired_width(280.0));
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Carpeta larp.exe (Base)", "Contiene larp.exe y shader-replace/.", self.cfg.larp_bin_dir != d.larp_bin_dir, None, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.larp_bin_dir).desired_width(280.0));
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Carpeta de datos y settings.ini", "Vacío = ~/.local/share/svicide", !self.cfg.data_dir.is_empty(), None, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.data_dir).desired_width(280.0));
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Carpeta caché de shaders", "Vacío = ~/.cache/svicide", !self.cfg.cache_dir.is_empty(), None, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.cache_dir).desired_width(280.0));
                });
            }
            SettingsSub::Avanzado => {
                theme::option_row(ui, "Mesa RADV GPL (RADV_PERFTEST=gpl)", "Compilación paralela de pipelines Vulkan.", self.cfg.radv_gpl != d.radv_gpl, None, |ui| {
                    theme::toggle_pill(ui, &mut self.cfg.radv_gpl, "Off", "On")
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Switches extra del motor", "Claves CLAVE=VALOR;... para el runtime.", !self.cfg.extra_switches.is_empty(), None, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.extra_switches).desired_width(280.0));
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Parámetros extra de inicio", "Claves clave=valor;... de settings.ini.", !self.cfg.extra_f10.is_empty(), None, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.extra_f10).desired_width(280.0));
                });
                ui.add_space(5.0);
                theme::option_row(ui, "Variables de entorno extra", "KEY=VAL separadas por espacio.", !self.cfg.extra_env.is_empty(), None, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.extra_env).desired_width(280.0));
                });
            }
        });
    }

    fn draw_body(&mut self, ui: &mut egui::Ui) {
        match self.tab {
            MainTab::Jugar => self.draw_play(ui),
            MainTab::Ajustes => self.draw_settings(ui),
            MainTab::Mods => {
                ui.label(RichText::new("Shaders, Compiler & Mods").strong().size(26.0).color(theme::TEXT_HI));
                ui.label(RichText::new("Estado del runtime sVIcide 1.0.0, d3dcompiler_47.dll y mod menu (F2).").size(12.0).color(theme::TEXT_LO));
                ui.add_space(12.0);

                let rt_dir = PathBuf::from(self.cfg.svicide_runtime_dir.trim());
                let exe_p = self.cfg.svicide_exe_path();
                theme::option_row(
                    ui,
                    "sVIcide 1.0.0 Runtime (ejecutable + build-info.json)",
                    &format!("{} ({})", exe_p.display(), if exe_p.is_file() { "OK" } else { "No hallado" }),
                    exe_p.is_file(),
                    None,
                    |ui| {
                        if ui.button("Abrir carpeta").clicked() {
                            self.open_target(&rt_dir);
                        }
                    },
                );

                ui.add_space(6.0);

                let comp_p = rt_dir.join("d3dcompiler_47.dll");
                let comp_sub = if comp_p.is_file() {
                    "Instalado y verificado junto al runtime.".to_string()
                } else if let Some(ref p_txt) = self.downloader.progress_text {
                    p_txt.clone()
                } else {
                    "Requerido para compilar shaders DXIL bajo Wine/Proton.".to_string()
                };
                theme::option_row(
                    ui,
                    "Compilador de shaders (d3dcompiler_47.dll)",
                    &comp_sub,
                    comp_p.is_file(),
                    None,
                    |ui| {
                        if !comp_p.is_file() {
                            if let Some(req) = self.missing_reqs.first().cloned() {
                                let can_dl = self.downloader.active_id.is_none();
                                if ui.add_enabled(can_dl, egui::Button::new("Descargar")).on_hover_text(req.reason).clicked() {
                                    self.downloader.start_download(&rt_dir, req);
                                }
                            }
                        }
                        if ui.button("Verificar").clicked() {
                            self.install_d3dcompiler();
                        }
                    },
                );

                ui.add_space(6.0);

                let mod_asi = ["mods/sVIcideMenu.asi", "mods/BogdyMenu.asi", "mods_disabled/sVIcideMenu.asi", "mods_disabled/BogdyMenu.asi"]
                    .iter()
                    .map(|rel| rt_dir.join(rel))
                    .find(|p| p.is_file())
                    .unwrap_or_else(|| rt_dir.join("mods/sVIcideMenu.asi"));
                theme::option_row(
                    ui,
                    "sVIcide Mod Menu (Tecla F2)",
                    &format!("Estado: {}", if mod_asi.is_file() { "Instalado" } else { "Falta" }),
                    mod_asi.is_file(),
                    None,
                    |ui| {
                        theme::toggle_pill(ui, &mut self.cfg.svicide_menu_f2, "Off", "On");
                    },
                );
            }
            MainTab::Sistema => {
                ui.label(RichText::new("PC Setup").strong().size(26.0).color(theme::TEXT_HI));
                ui.label(RichText::new("Verificación de hardware AMD Radeon, sesión Wayland/X11, RADV y carpetas.").size(12.0).color(theme::TEXT_LO));
                ui.add_space(12.0);

                let session = env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".into());
                let wayland = env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "none".into());
                theme::option_row(
                    ui,
                    "GPU & Vulkan ICD",
                    &format!("{} · Session={session} · Wayland={wayland} · ICD=RADV", self.gpu.label),
                    true,
                    None,
                    |ui| {
                        if ui.button("Comprobar").clicked() {
                            self.log_msg(format!("[+] Entorno -> {} | Session={session}, WAYLAND_DISPLAY={wayland}, ICD=RADV", self.gpu.label));
                        }
                    },
                );

                ui.add_space(6.0);

                let data_p = self.cfg.effective_data_dir();
                theme::option_row(ui, "Carpeta de datos, saves y settings.ini", &data_p.display().to_string(), data_p.exists(), None, |ui| {
                    if ui.button("Abrir").clicked() {
                        self.open_target(&data_p);
                    }
                });

                ui.add_space(6.0);

                let cache_p = self.cfg.effective_cache_dir();
                theme::option_row(ui, "Carpeta de caché de pipelines", &cache_p.display().to_string(), cache_p.exists(), None, |ui| {
                    if ui.button("Abrir").clicked() {
                        self.open_target(&cache_p);
                    }
                });
            }
            MainTab::Registros => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Console (Salida en vivo)").strong().size(26.0).color(theme::TEXT_HI));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Limpiar").clicked() {
                            self.console_out.clear();
                        }
                        if ui.button("Ver último log").clicked() {
                            let logs_dir = self.cfg.effective_data_dir().join("logs");
                            if let Ok(rd) = fs::read_dir(&logs_dir) {
                                let mut files: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
                                files.sort();
                                if let Some(last) = files.last() {
                                    if let Ok(txt) = fs::read_to_string(last) {
                                        self.console_out.push_str(&format!("\n--- {} ---\n", last.display()));
                                        let start = txt.len().saturating_sub(12_000);
                                        self.console_out.push_str(&txt[start..]);
                                    }
                                }
                            }
                        }
                    });
                });
                ui.add_space(10.0);
                egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.console_out)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY)
                            .desired_rows(24),
                    );
                });
            }
        }
    }
}

impl eframe::App for LauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let runtime_base = PathBuf::from(self.cfg.svicide_runtime_dir.trim());
        self.downloader.poll_events(&runtime_base, &mut self.missing_reqs);
        if self.downloader.active_id.is_some() { ctx.request_repaint(); }
        self.poll_process(ctx);
        self.draw_sidebar(ctx);
        self.draw_bottom_bar(ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(theme::BG_MAIN).inner_margin(Margin::symmetric(24.0, 18.0)))
            .show(ctx, |ui| self.draw_body(ui));
        if self.cfg != self.last_saved {
            self.cfg.save();
            self.last_saved = self.cfg.clone();
        }
    }
}

fn main() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 730.0])
            .with_min_inner_size([920.0, 580.0]),
        ..Default::default()
    };
    eframe::run_native(
        "sVIcide 1.0.0 — AMD Radeon Launcher",
        opts,
        Box::new(|cc| {
            theme::apply_svicide_theme(&cc.egui_ctx);
            Ok(Box::new(LauncherApp::default()))
        }),
    )
}
