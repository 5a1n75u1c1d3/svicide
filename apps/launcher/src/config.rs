use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(target_os = "windows")]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(target_os = "windows")]
pub fn apply_no_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(target_os = "windows"))]
pub fn apply_no_window(_cmd: &mut Command) {}

pub fn unix_ts() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn launcher_log_path() -> PathBuf {
    let d = config_dir().join("logs");
    let _ = fs::create_dir_all(&d);
    d.join("launcher.log")
}

pub fn append_launcher_log(line: &str) {
    let path = launcher_log_path();
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[{}] {}", unix_ts(), line);
    }
}

fn file_non_empty(path: &Path) -> bool {
    path.is_file() && path.metadata().map(|m| m.len() > 0).unwrap_or(false)
}

pub fn check_windows_runtime_deps(rt_root: &Path) -> Vec<String> {
    let mut missing = Vec::new();
    let has_engine = file_non_empty(&rt_root.join("victory-amd.exe"))
        || file_non_empty(&rt_root.join("svicide-runtime.exe"));
    if !has_engine {
        missing.push(format!(
            "victory-amd.exe (o svicide-runtime.exe) en {}",
            rt_root.display()
        ));
    }
    let required_rel: [&[&str]; 6] = [
        &["D3D12", "D3D12Core.dll"],
        &["fsr", "amd_fidelityfx_loader_dx12.dll"],
        &["fsr", "amd_fidelityfx_upscaler_dx12.dll"],
        &["fsr", "amd_fidelityfx_framegeneration_dx12.dll"],
        &["SDL3.dll"],
        &["d3dcompiler_47.dll"],
    ];
    for parts in required_rel {
        let mut p = rt_root.to_path_buf();
        for seg in parts {
            p.push(seg);
        }
        if !file_non_empty(&p) {
            missing.push(parts.join("\\"));
        }
    }
    #[cfg(target_os = "windows")]
    {
        let sys_root = env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let sys32 = PathBuf::from(sys_root).join("System32");
        let vc_dlls = ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"];
        let vc_missing: Vec<&str> = vc_dlls
            .into_iter()
            .filter(|dll| !file_non_empty(&rt_root.join(dll)) && !file_non_empty(&sys32.join(dll)))
            .collect();
        if !vc_missing.is_empty() {
            missing.push(format!(
                "Visual C++ Redistributable x64 (faltan: {}). Instala con: winget install --id Microsoft.VCRedist.2015+.x64  o  https://aka.ms/vs/17/release/vc_redist.x64.exe",
                vc_missing.join(", ")
            ));
        }
    }
    missing
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EngineBackend {
    #[serde(alias = "VictoryBogdyV24")]
    SvicideRuntime,
    OrigLarp,
    #[serde(alias = "VodkaHybrid")]
    SvicideHybrid,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VramProfile {
    Vram8Gb,
    Vram12Gb,
    Unlimited,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MainTab {
    Jugar,
    Ajustes,
    Mods,
    Sistema,
    Registros,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsSub {
    Pantalla,
    Reescalado,
    Calidad,
    Efectos,
    RatonTeclado,
    Mando,
    JuegoLanzador,
    Carpetas,
    Avanzado,
}

#[derive(Clone)]
pub struct GpuSummary {
    pub label: String,
    pub vram_mb: u64,
}

pub fn detect_amd_gpu() -> GpuSummary {
    #[cfg(target_os = "linux")]
    {
        if let Ok(entries) = fs::read_dir("/sys/class/drm") {
            let mut best: Option<GpuSummary> = None;
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if !name_str.starts_with("card") || name_str.contains('-') {
                    continue;
                }
                let dev = entry.path().join("device");
                let vendor = fs::read_to_string(dev.join("vendor")).unwrap_or_default();
                if !vendor.trim().eq_ignore_ascii_case("0x1002") {
                    continue;
                }
                let dev_id = fs::read_to_string(dev.join("device"))
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                let vram_bytes: u64 = fs::read_to_string(dev.join("mem_info_vram_total"))
                    .unwrap_or_default()
                    .trim()
                    .parse()
                    .unwrap_or(0);
                let vram_mb = vram_bytes / (1024 * 1024);
                let label = if vram_mb > 0 {
                    format!("AMD Radeon ({dev_id}) · {} MB VRAM", vram_mb)
                } else {
                    format!("AMD Radeon ({dev_id})")
                };
                let cand = GpuSummary { label, vram_mb };
                if best.as_ref().map(|b| cand.vram_mb >= b.vram_mb).unwrap_or(true) {
                    best = Some(cand);
                }
            }
            if let Some(gpu) = best {
                return gpu;
            }
        }
    }
    GpuSummary {
        label: "AMD Radeon (RDNA 2 / RDNA 3 / RDNA 4)".into(),
        vram_mb: 8192,
    }
}

fn default_true() -> bool {
    true
}

fn default_svicide_runtime_dir() -> String {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("victory-amd.exe").is_file()
                || dir.join("svicide-runtime.exe").is_file()
                || dir.join("build-info.json").is_file()
            {
                return dir.to_string_lossy().into_owned();
            }
            #[cfg(target_os = "windows")]
            {
                return dir.to_string_lossy().into_owned();
            }
        }
    }
    env::var("HOME")
        .map(|h| format!("{h}/Downloads/sVIcide-1.0.0"))
        .unwrap_or_else(|_| "sVIcide-1.0.0".into())
}

fn default_larp_bin_dir() -> String {
    env::var("HOME")
        .map(|h| format!("{h}/Downloads/bin"))
        .unwrap_or_else(|_| "bin".into())
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SvicideConfig {
    pub game_exe: String,
    pub backend: EngineBackend,
    #[serde(alias = "bogdy_v24_dir")]
    pub svicide_runtime_dir: String,
    pub larp_bin_dir: String,
    #[serde(default = "default_true", alias = "bogdy_menu_f2")]
    pub svicide_menu_f2: bool,
    #[serde(default = "default_true")]
    pub discord_presence: bool,
    #[serde(default = "default_true")]
    pub radv_gpl: bool,
    #[serde(default = "default_true")]
    pub skip_intro: bool,
    pub console_profile: String,
    pub resolution: String,
    pub ultrawide: String,
    pub display_mode: String,
    pub frame_rate: String,
    pub hdr_mode: String,
    pub sync_interval: String,
    pub upscaler: String,
    pub fsr_version: String,
    pub upscaler_mode: String,
    pub upscaler_sharpening: String,
    pub frame_generation: String,
    pub frame_generator: String,
    pub antilag2: String,
    pub fsr_hudless: String,
    pub taa: String,
    pub vram_profile: VramProfile,
    pub ray_tracing: String,
    pub rt_true_off: bool,
    pub texture_detail: String,
    pub anisotropy: String,
    pub tex_lod_scale_global: String,
    pub lod_scale: String,
    pub grass_lod: String,
    pub directional_shadow_quality: String,
    pub local_shadow_quality: String,
    pub reflection_quality: String,
    pub global_illumination_quality: String,
    pub volumetrics_quality: String,
    pub water_quality: String,
    pub async_compute_enabled: String,
    pub vrs_enabled: String,
    pub first_person: String,
    pub motion_blur: String,
    pub exposure: String,
    pub gamma: String,
    pub mnk_enabled: bool,
    pub native_aim: bool,
    pub aim_sensitivity: f32,
    pub stick_sensitivity: f32,
    pub invert_y: bool,
    pub menu_mouse: bool,
    pub prompts: String,
    pub ds_triggers: bool,
    pub ds_haptics: bool,
    pub ds_lightbar: bool,
    pub language: String,
    pub fps_mode: String,
    pub panel_scale: f32,
    pub data_dir: String,
    pub cache_dir: String,
    pub extra_switches: String,
    pub extra_f10: String,
    pub extra_env: String,
}

impl Default for SvicideConfig {
    fn default() -> Self {
        Self {
            game_exe: String::new(),
            backend: EngineBackend::SvicideRuntime,
            svicide_runtime_dir: default_svicide_runtime_dir(),
            larp_bin_dir: default_larp_bin_dir(),
            svicide_menu_f2: true,
            discord_presence: true,
            radv_gpl: true,
            skip_intro: true,
            console_profile: "series-x".into(),
            resolution: "1920x1080".into(),
            ultrawide: "auto".into(),
            display_mode: "fullscreen".into(),
            frame_rate: "unlimited".into(),
            hdr_mode: "off".into(),
            sync_interval: "default".into(),
            upscaler: "fsr".into(),
            fsr_version: "3.1".into(),
            upscaler_mode: "quality".into(),
            upscaler_sharpening: "0.5".into(),
            frame_generation: "2x".into(),
            frame_generator: "fsr".into(),
            antilag2: "on".into(),
            fsr_hudless: "off".into(),
            taa: "default".into(),
            vram_profile: VramProfile::Vram8Gb,
            ray_tracing: "off".into(),
            rt_true_off: true,
            texture_detail: "default".into(),
            anisotropy: "16x".into(),
            tex_lod_scale_global: "default".into(),
            lod_scale: "default".into(),
            grass_lod: "default".into(),
            directional_shadow_quality: "medium".into(),
            local_shadow_quality: "medium".into(),
            reflection_quality: "medium".into(),
            global_illumination_quality: "default".into(),
            volumetrics_quality: "default".into(),
            water_quality: "default".into(),
            async_compute_enabled: "on".into(),
            vrs_enabled: "default".into(),
            first_person: "default".into(),
            motion_blur: "off".into(),
            exposure: "0.0".into(),
            gamma: "default".into(),
            mnk_enabled: true,
            native_aim: true,
            aim_sensitivity: 0.0015,
            stick_sensitivity: 0.135,
            invert_y: false,
            menu_mouse: true,
            prompts: "auto".into(),
            ds_triggers: true,
            ds_haptics: true,
            ds_lightbar: true,
            language: "es".into(),
            fps_mode: "off".into(),
            panel_scale: 1.0,
            data_dir: String::new(),
            cache_dir: String::new(),
            extra_switches: String::new(),
            extra_f10: String::new(),
            extra_env: String::new(),
        }
    }
}

pub fn config_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    let base = env::var("APPDATA")
        .or_else(|_| env::var("LOCALAPPDATA"))
        .or_else(|_| env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    #[cfg(not(target_os = "windows"))]
    let base = env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|_| env::var("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|_| PathBuf::from("."));
    let d = base.join("svicide");
    let _ = fs::create_dir_all(&d);
    d
}

pub fn default_svicide_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        return env::var("LOCALAPPDATA")
            .or_else(|_| env::var("APPDATA"))
            .or_else(|_| env::var("USERPROFILE"))
            .map(|h| PathBuf::from(h).join("sVIcide").join("data"))
            .unwrap_or_else(|_| config_dir().join("data"));
    }
    #[cfg(not(target_os = "windows"))]
    {
        env::var("HOME")
            .map(|h| PathBuf::from(h).join(".local/share/svicide"))
            .unwrap_or_else(|_| PathBuf::from("svicide-data"))
    }
}

pub fn open_url_in_os(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        apply_no_window(&mut c);
        c
    };
    #[cfg(not(target_os = "windows"))]
    let mut cmd = {
        let mut c = Command::new("sh");
        c.env_remove("LD_LIBRARY_PATH").args([
            "-c",
            "xdg-open \"$1\" >/dev/null 2>&1 || gio open \"$1\" >/dev/null 2>&1 || firefox \"$1\" >/dev/null 2>&1",
            "_",
            url,
        ]);
        c
    };
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("No se pudo abrir {url}: {e}"))
}

pub fn open_path_in_os(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("La ruta no existe: {}", path.display()));
    }
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.env_remove("LD_LIBRARY_PATH").arg(path);
        c
    };
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("explorer");
        c.arg(path);
        c
    };
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("No se pudo abrir {}: {e}", path.display()))
}

impl SvicideConfig {
    pub fn load() -> Self {
        let path = config_dir().join("config.json");
        let existed = path.is_file();
        let mut cfg: Self = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        if !existed {
            let gpu = detect_amd_gpu();
            if gpu.vram_mb > 17_408 {
                cfg.apply_amd_16gb_recommended();
                cfg.vram_profile = VramProfile::Unlimited;
            } else if gpu.vram_mb > 9_216 {
                cfg.apply_amd_16gb_recommended();
            } else {
                cfg.apply_amd_8gb_balanced();
            }
        }

        if cfg.game_exe.is_empty() {
            #[cfg(target_os = "windows")]
            let home = env::var("USERPROFILE").unwrap_or_default();
            #[cfg(not(target_os = "windows"))]
            let home = env::var("HOME").unwrap_or_default();
            let candidates = [
                format!("{home}/Downloads/GTA6.Xbox.v1.0.2.1-CYBERLEEK/game_scarlett_master.exe"),
                "game_scarlett_master.exe".into(),
                "../game_scarlett_master.exe".into(),
            ];
            for c in candidates {
                if PathBuf::from(&c).is_file() {
                    cfg.game_exe = c;
                    break;
                }
            }
        }
        cfg
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(config_dir().join("config.json"), json);
        }
        let game_dir = Path::new(self.game_exe.trim())
            .parent()
            .unwrap_or_else(|| Path::new(""));
        let _ = self.sync_all_ini_targets(game_dir);
    }

    pub fn apply_amd_8gb_balanced(&mut self) {
        self.backend = EngineBackend::SvicideRuntime;
        self.console_profile = "series-x".into();
        self.vram_profile = VramProfile::Vram8Gb;
        self.resolution = "1920x1080".into();
        self.display_mode = "fullscreen".into();
        self.upscaler = "fsr".into();
        self.fsr_version = "3.1".into();
        self.upscaler_mode = "quality".into();
        self.upscaler_sharpening = "0.5".into();
        self.frame_generation = "2x".into();
        self.frame_generator = "fsr".into();
        self.ray_tracing = "off".into();
        self.rt_true_off = true;
        self.anisotropy = "16x".into();
        self.tex_lod_scale_global = "default".into();
        self.antilag2 = "on".into();
        self.motion_blur = "off".into();
        self.radv_gpl = true;
    }

    pub fn apply_amd_16gb_recommended(&mut self) {
        self.apply_amd_8gb_balanced();
        self.vram_profile = VramProfile::Vram12Gb;
        self.resolution = "2560x1440".into();
        self.upscaler_mode = "ultra quality".into();
        self.ray_tracing = "full".into();
        self.directional_shadow_quality = "high".into();
        self.local_shadow_quality = "high".into();
        self.reflection_quality = "high".into();
    }

    pub fn apply_amd_high_fps(&mut self) {
        self.apply_amd_8gb_balanced();
        self.console_profile = "series-s".into();
        self.upscaler_mode = "balanced".into();
        self.frame_generation = "2x".into();
        self.ray_tracing = "off".into();
        self.rt_true_off = true;
    }

    pub fn sub_modified(&self, sub: SettingsSub) -> usize {
        let d = Self::default();
        match sub {
            SettingsSub::Pantalla => {
                (self.console_profile != d.console_profile) as usize
                    + (self.resolution != d.resolution) as usize
                    + (self.ultrawide != d.ultrawide) as usize
                    + (self.display_mode != d.display_mode) as usize
                    + (self.frame_rate != d.frame_rate) as usize
                    + (self.hdr_mode != d.hdr_mode) as usize
                    + (self.sync_interval != d.sync_interval) as usize
            }
            SettingsSub::Reescalado => {
                (self.upscaler != d.upscaler) as usize
                    + (self.fsr_version != d.fsr_version) as usize
                    + (self.upscaler_mode != d.upscaler_mode) as usize
                    + (self.upscaler_sharpening != d.upscaler_sharpening) as usize
                    + (self.frame_generation != d.frame_generation) as usize
                    + (self.frame_generator != d.frame_generator) as usize
                    + (self.antilag2 != d.antilag2) as usize
                    + (self.fsr_hudless != d.fsr_hudless) as usize
                    + (self.taa != d.taa) as usize
            }
            SettingsSub::Calidad => {
                (self.vram_profile != d.vram_profile) as usize
                    + (self.ray_tracing != d.ray_tracing) as usize
                    + (self.rt_true_off != d.rt_true_off) as usize
                    + (self.texture_detail != d.texture_detail) as usize
                    + (self.anisotropy != d.anisotropy) as usize
                    + (self.tex_lod_scale_global != d.tex_lod_scale_global) as usize
                    + (self.lod_scale != d.lod_scale) as usize
                    + (self.grass_lod != d.grass_lod) as usize
                    + (self.directional_shadow_quality != d.directional_shadow_quality) as usize
                    + (self.local_shadow_quality != d.local_shadow_quality) as usize
                    + (self.reflection_quality != d.reflection_quality) as usize
                    + (self.global_illumination_quality != d.global_illumination_quality) as usize
                    + (self.volumetrics_quality != d.volumetrics_quality) as usize
                    + (self.water_quality != d.water_quality) as usize
                    + (self.async_compute_enabled != d.async_compute_enabled) as usize
                    + (self.vrs_enabled != d.vrs_enabled) as usize
            }
            SettingsSub::Efectos => {
                (self.first_person != d.first_person) as usize
                    + (self.motion_blur != d.motion_blur) as usize
                    + (self.exposure != d.exposure) as usize
                    + (self.gamma != d.gamma) as usize
            }
            SettingsSub::RatonTeclado => {
                (self.mnk_enabled != d.mnk_enabled) as usize
                    + (self.native_aim != d.native_aim) as usize
                    + ((self.aim_sensitivity - d.aim_sensitivity).abs() > 0.00005) as usize
                    + ((self.stick_sensitivity - d.stick_sensitivity).abs() > 0.001) as usize
                    + (self.invert_y != d.invert_y) as usize
                    + (self.menu_mouse != d.menu_mouse) as usize
                    + (self.prompts != d.prompts) as usize
            }
            SettingsSub::Mando => {
                (self.ds_triggers != d.ds_triggers) as usize
                    + (self.ds_haptics != d.ds_haptics) as usize
                    + (self.ds_lightbar != d.ds_lightbar) as usize
            }
            SettingsSub::JuegoLanzador => {
                (self.svicide_menu_f2 != d.svicide_menu_f2) as usize
                    + (self.discord_presence != d.discord_presence) as usize
                    + (self.skip_intro != d.skip_intro) as usize
                    + (self.language != d.language) as usize
                    + (self.fps_mode != d.fps_mode) as usize
                    + ((self.panel_scale - d.panel_scale).abs() > 0.01) as usize
            }
            SettingsSub::Carpetas => {
                (self.svicide_runtime_dir != d.svicide_runtime_dir) as usize
                    + (self.larp_bin_dir != d.larp_bin_dir) as usize
                    + (!self.data_dir.is_empty()) as usize
                    + (!self.cache_dir.is_empty()) as usize
            }
            SettingsSub::Avanzado => {
                (self.backend != d.backend) as usize
                    + (self.radv_gpl != d.radv_gpl) as usize
                    + (!self.extra_switches.is_empty()) as usize
                    + (!self.extra_f10.is_empty()) as usize
                    + (!self.extra_env.is_empty()) as usize
            }
        }
    }

    pub fn total_modified(&self) -> usize {
        use SettingsSub::*;
        [Pantalla, Reescalado, Calidad, Efectos, RatonTeclado, Mando, JuegoLanzador, Carpetas, Avanzado]
            .into_iter()
            .map(|s| self.sub_modified(s))
            .sum()
    }

    pub fn reset_sub(&mut self, sub: SettingsSub) {
        let d = Self::default();
        match sub {
            SettingsSub::Pantalla => {
                self.console_profile = d.console_profile;
                self.resolution = d.resolution;
                self.ultrawide = d.ultrawide;
                self.display_mode = d.display_mode;
                self.frame_rate = d.frame_rate;
                self.hdr_mode = d.hdr_mode;
                self.sync_interval = d.sync_interval;
            }
            SettingsSub::Reescalado => {
                self.upscaler = d.upscaler;
                self.fsr_version = d.fsr_version;
                self.upscaler_mode = d.upscaler_mode;
                self.upscaler_sharpening = d.upscaler_sharpening;
                self.frame_generation = d.frame_generation;
                self.frame_generator = d.frame_generator;
                self.antilag2 = d.antilag2;
                self.fsr_hudless = d.fsr_hudless;
                self.taa = d.taa;
            }
            SettingsSub::Calidad => {
                self.vram_profile = d.vram_profile;
                self.ray_tracing = d.ray_tracing;
                self.rt_true_off = d.rt_true_off;
                self.texture_detail = d.texture_detail;
                self.anisotropy = d.anisotropy;
                self.tex_lod_scale_global = d.tex_lod_scale_global;
                self.lod_scale = d.lod_scale;
                self.grass_lod = d.grass_lod;
                self.directional_shadow_quality = d.directional_shadow_quality;
                self.local_shadow_quality = d.local_shadow_quality;
                self.reflection_quality = d.reflection_quality;
                self.global_illumination_quality = d.global_illumination_quality;
                self.volumetrics_quality = d.volumetrics_quality;
                self.water_quality = d.water_quality;
                self.async_compute_enabled = d.async_compute_enabled;
                self.vrs_enabled = d.vrs_enabled;
            }
            SettingsSub::Efectos => {
                self.first_person = d.first_person;
                self.motion_blur = d.motion_blur;
                self.exposure = d.exposure;
                self.gamma = d.gamma;
            }
            SettingsSub::RatonTeclado => {
                self.mnk_enabled = d.mnk_enabled;
                self.native_aim = d.native_aim;
                self.aim_sensitivity = d.aim_sensitivity;
                self.stick_sensitivity = d.stick_sensitivity;
                self.invert_y = d.invert_y;
                self.menu_mouse = d.menu_mouse;
                self.prompts = d.prompts;
            }
            SettingsSub::Mando => {
                self.ds_triggers = d.ds_triggers;
                self.ds_haptics = d.ds_haptics;
                self.ds_lightbar = d.ds_lightbar;
            }
            SettingsSub::JuegoLanzador => {
                self.svicide_menu_f2 = d.svicide_menu_f2;
                self.discord_presence = d.discord_presence;
                self.skip_intro = d.skip_intro;
                self.language = d.language;
                self.fps_mode = d.fps_mode;
                self.panel_scale = d.panel_scale;
            }
            SettingsSub::Carpetas => {
                self.svicide_runtime_dir = d.svicide_runtime_dir;
                self.larp_bin_dir = d.larp_bin_dir;
                self.data_dir = d.data_dir;
                self.cache_dir = d.cache_dir;
            }
            SettingsSub::Avanzado => {
                self.backend = d.backend;
                self.radv_gpl = d.radv_gpl;
                self.extra_switches = d.extra_switches;
                self.extra_f10 = d.extra_f10;
                self.extra_env = d.extra_env;
            }
        }
    }

    pub fn svicide_exe_path(&self) -> PathBuf {
        let dir = PathBuf::from(self.svicide_runtime_dir.trim());
        let canonical = dir.join("victory-amd.exe");
        if canonical.is_file() {
            canonical
        } else {
            let renamed = dir.join("svicide-runtime.exe");
            if renamed.is_file() { renamed } else { canonical }
        }
    }

    pub fn larp_exe_path(&self) -> PathBuf {
        PathBuf::from(self.larp_bin_dir.trim()).join("larp.exe")
    }

    pub fn effective_data_dir(&self) -> PathBuf {
        if self.data_dir.trim().is_empty() {
            default_svicide_data_dir()
        } else {
            PathBuf::from(self.data_dir.trim())
        }
    }

    pub fn effective_cache_dir(&self) -> PathBuf {
        if self.cache_dir.trim().is_empty() {
            #[cfg(target_os = "windows")]
            {
                return env::var("LOCALAPPDATA")
                    .or_else(|_| env::var("APPDATA"))
                    .or_else(|_| env::var("USERPROFILE"))
                    .map(|h| PathBuf::from(h).join("sVIcide").join("cache"))
                    .unwrap_or_else(|_| config_dir().join("cache"));
            }
            #[cfg(not(target_os = "windows"))]
            {
                env::var("HOME")
                    .map(|h| PathBuf::from(h).join(".cache/svicide"))
                    .unwrap_or_else(|_| config_dir().join("cache"))
            }
        } else {
            PathBuf::from(self.cache_dir.trim())
        }
    }

    pub fn logs_dir(&self) -> PathBuf {
        let d = self.effective_data_dir().join("logs");
        let _ = fs::create_dir_all(&d);
        d
    }

    pub fn game_exe_exists(&self) -> bool {
        let s = self.game_exe.trim();
        !s.is_empty() && Path::new(s).is_file()
    }

    pub fn runner_script_path(&self) -> PathBuf {
        #[cfg(target_os = "windows")]
        {
            match self.backend {
                EngineBackend::SvicideRuntime | EngineBackend::SvicideHybrid => self.svicide_exe_path(),
                EngineBackend::OrigLarp => self.larp_exe_path(),
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            match self.backend {
                EngineBackend::SvicideRuntime => PathBuf::from(self.svicide_runtime_dir.trim()).join("linux/play.sh"),
                EngineBackend::OrigLarp => self.larp_exe_path(),
                EngineBackend::SvicideHybrid => env::var("HOME")
                    .map(|h| PathBuf::from(h).join("src/svicide/linux/run.sh"))
                    .unwrap_or_else(|_| PathBuf::from("linux/run.sh")),
            }
        }
    }

    pub fn render_svicide_settings_ini(&self) -> String {
        let rt_val = if self.ray_tracing == "off" {
            "off"
        } else {
            self.ray_tracing.as_str()
        };
        format!(
            "[picture]\nlanguage = {}\npicture_mode = {}\nresolution = {}\nultrawide = {}\ndisplay_mode = {}\nframe_rate = {}\nupscaler = {}\nfsr_version = {}\nupscaler_mode = {}\nupscaler_sharpening = {}\nexposure = {}\nframe_generation = {}\nframe_generator = {}\ntexture_detail = {}\nanisotropy = {}\nfirst_person = {}\ndiscord_presence = {}\nskip_intro = {}\ntaa = {}\nmotion_blur = {}\ngamma = {}\nsync_interval = {}\n\n[untested]\ndirectional_shadow_quality = {}\nglobal_illumination_quality = {}\nlocal_shadow_quality = {}\nreflection_quality = {}\nvolumetrics_quality = {}\nwater_quality = {}\nasync_compute_enabled = {}\ngrass_lod = {}\nlod_scale = {}\ntex_lod_scale_global = {}\nvrs_enabled = {}\n\n[controls]\nray_tracing = {}\nfps_mode = {}\nantilag2 = {}\nfsr_hudless = {}\n",
            self.language,
            self.console_profile,
            self.resolution,
            self.ultrawide,
            self.display_mode,
            self.frame_rate,
            self.upscaler,
            self.fsr_version,
            self.upscaler_mode,
            self.upscaler_sharpening,
            self.exposure,
            self.frame_generation,
            self.frame_generator,
            self.texture_detail,
            self.anisotropy,
            self.first_person,
            if self.discord_presence { "on" } else { "off" },
            if self.skip_intro { "on" } else { "off" },
            self.taa,
            self.motion_blur,
            self.gamma,
            self.sync_interval,
            self.directional_shadow_quality,
            self.global_illumination_quality,
            self.local_shadow_quality,
            self.reflection_quality,
            self.volumetrics_quality,
            self.water_quality,
            self.async_compute_enabled,
            self.grass_lod,
            self.lod_scale,
            self.tex_lod_scale_global,
            self.vrs_enabled,
            rt_val,
            self.fps_mode,
            self.antilag2,
            self.fsr_hudless,
        )
    }

    pub fn render_bindings_ini(&self) -> String {
        format!(
            "[Mouse]\nEnabled={}\nNativeAim={}\nAimSensitivity={:.4}\nStickSensitivity={:.3}\nInvertY={}\nMenuMouse={}\n",
            self.mnk_enabled as u8,
            self.native_aim as u8,
            self.aim_sensitivity,
            self.stick_sensitivity,
            self.invert_y as u8,
            self.menu_mouse as u8,
        )
    }

    pub fn sync_all_ini_targets(&self, game_dir: &Path) -> Vec<PathBuf> {
        let ini_txt = self.render_svicide_settings_ini();
        let bindings_txt = self.render_bindings_ini();

        let title_data = self.effective_data_dir().join("data/7952987A");
        let mut dirs = vec![config_dir(), title_data];
        if !game_dir.as_os_str().is_empty() && game_dir.is_dir() {
            dirs.push(game_dir.to_path_buf());
        }
        let bin_dir = PathBuf::from(self.larp_bin_dir.trim());
        if bin_dir.is_dir() {
            dirs.push(bin_dir);
        }

        let mut written = Vec::new();
        for d in dirs {
            if fs::create_dir_all(&d).is_ok() {
                let s_file = d.join("settings.ini");
                let b_file = d.join("bindings.ini");
                if fs::write(&s_file, &ini_txt).is_ok() {
                    written.push(s_file);
                }
                let _ = fs::write(&b_file, &bindings_txt);
            }
        }
        written
    }

    pub fn build_f10_start_string(&self) -> String {
        let mut items = vec![
            format!("language={}", self.language),
            format!("picture_mode={}", self.console_profile),
            format!("resolution={}", self.resolution),
            format!("ultrawide={}", self.ultrawide),
            format!("display_mode={}", self.display_mode),
            format!("frame_rate={}", self.frame_rate),
            format!("upscaler={}", self.upscaler),
            format!("fsr_version={}", self.fsr_version),
            format!("upscaler_mode={}", self.upscaler_mode),
            format!("upscaler_sharpening={}", self.upscaler_sharpening),
            format!("exposure={}", self.exposure),
            format!("frame_generation={}", self.frame_generation),
            format!("frame_generator={}", self.frame_generator),
            format!("texture_detail={}", self.texture_detail),
            format!("anisotropy={}", self.anisotropy),
            format!("first_person={}", self.first_person),
            format!("motion_blur={}", self.motion_blur),
            format!("gamma={}", self.gamma),
            format!("sync_interval={}", self.sync_interval),
            format!("taa={}", self.taa),
            format!("directional_shadow_quality={}", self.directional_shadow_quality),
            format!("global_illumination_quality={}", self.global_illumination_quality),
            format!("local_shadow_quality={}", self.local_shadow_quality),
            format!("reflection_quality={}", self.reflection_quality),
            format!("volumetrics_quality={}", self.volumetrics_quality),
            format!("water_quality={}", self.water_quality),
            format!("async_compute_enabled={}", self.async_compute_enabled),
            format!("grass_lod={}", self.grass_lod),
            format!("lod_scale={}", self.lod_scale),
            format!("tex_lod_scale_global={}", self.tex_lod_scale_global),
            format!("vrs_enabled={}", self.vrs_enabled),
            format!("ray_tracing={}", self.ray_tracing),
            format!("fps_mode={}", self.fps_mode),
            format!("antilag2={}", self.antilag2),
            format!("fsr_hudless={}", self.fsr_hudless),
        ];
        if !self.extra_f10.trim().is_empty() {
            items.push(self.extra_f10.trim().trim_matches(';').to_string());
        }
        items.join(";")
    }

    pub fn build_launcher_switches(&self) -> String {
        let (stream_mb, card_mb) = match self.vram_profile {
            VramProfile::Vram8Gb => ("2200", "6200"),
            VramProfile::Vram12Gb => ("6144", "11264"),
            VramProfile::Unlimited => ("12288", "20480"),
        };
        let rt_switch = if self.ray_tracing == "off" { "off" } else { "hardware" };
        let mut sw = vec![
            "REVERB_BYPASS=1".to_string(),
            format!("RT={rt_switch}"),
            format!("RESOLUTION={}", self.resolution),
            format!("FRAME_GENERATOR={}", self.frame_generator),
            format!("STREAM_BUDGET_MB={stream_mb}"),
            format!("CARD_BUDGET_MB={card_mb}"),
        ];
        if self.vram_profile == VramProfile::Vram8Gb {
            sw.push("KEPT_MIPS_MB=512".to_string());
            sw.push("VRAM_TARGET_PCT=85".to_string());
        }
        if self.ultrawide == "on" || self.ultrawide == "off" {
            sw.push(format!("ULTRAWIDE={}", self.ultrawide));
        }
        if self.hdr_mode == "on" || self.hdr_mode == "off" || self.hdr_mode == "always" {
            sw.push(format!("HDR={}", self.hdr_mode));
        }
        if !self.extra_switches.trim().is_empty() {
            sw.push(self.extra_switches.trim().trim_matches(';').to_string());
        }
        sw.join(";")
    }

    #[cfg(target_os = "windows")]
    fn build_windows_engine_cmd(
        &self,
        prepare_only: bool,
        game_path: &Path,
        game_dir: &Path,
        data_dir: &Path,
        cache_dir: &Path,
        runtime_log: &Path,
    ) -> Result<Command, String> {
        let rt_root = PathBuf::from(self.svicide_runtime_dir.trim());
        let missing = check_windows_runtime_deps(&rt_root);
        if !missing.is_empty() {
            return Err(format!(
                "Faltan dependencias en Windows:\n- {}",
                missing.join("\n- ")
            ));
        }

        let exe = self.svicide_exe_path();
        let console_profile = if self.console_profile == "series-s" {
            "series-s"
        } else {
            "series-x"
        };

        let mut c = Command::new(&exe);
        c.current_dir(&rt_root);
        apply_no_window(&mut c);

        if prepare_only {
            c.arg("prepare");
        } else {
            c.arg("run")
                .arg(game_path)
                .arg("--execute")
                .args(["--console", console_profile]);
            match self.vram_profile {
                VramProfile::Vram8Gb => {
                    c.args(["--stream-budget", "2200", "--card-budget", "6200"]);
                }
                VramProfile::Vram12Gb => {
                    c.args(["--stream-budget", "6144", "--card-budget", "11264"]);
                }
                VramProfile::Unlimited => {}
            }
            if self.skip_intro {
                c.args(["--", "-skipToIIS"]);
            }
        }

        let raw_gd = game_dir.to_string_lossy().into_owned();
        let gd_clean = if raw_gd.len() > 3 {
            raw_gd.trim_end_matches(['\\', '/']).to_string()
        } else {
            raw_gd
        };

        c.env("BOGDY_CACHE_DIR", cache_dir)
            .env("BOGDY_DATA_DIR", data_dir)
            .env("BOGDY_GAME_DIR", &gd_clean)
            .env("BOGDY_FSR_PATH", rt_root.join("fsr"))
            .env("BOGDY_LOG_FILE", runtime_log)
            .env("BOGDY_LOG", "info")
            .env("BOGDY_REVERB_BYPASS", "1")
            .env("BOGDY_PROMPTS", &self.prompts)
            .env("BOGDY_PANEL_SCALE", format!("{:.2}", self.panel_scale))
            .env("BOGDY_DS_TRIGGERS", (self.ds_triggers as u8).to_string())
            .env("BOGDY_DS_HAPTICS", (self.ds_haptics as u8).to_string())
            .env("BOGDY_DS_LIGHTBAR", (self.ds_lightbar as u8).to_string())
            .env("BOGDY_MNK", (self.mnk_enabled as u8).to_string())
            .env("BOGDY_CORE_THREADS", "main")
            .env("BOGDY_DISPLAY_MODE", &self.display_mode)
            .env("VICTORY_GAME_DIR", &gd_clean)
            .env("VICTORY_PICTURE_MODE", console_profile)
            .env("VICTORY_LAUNCHER_SWITCHES", self.build_launcher_switches())
            .env("VICTORY_F10_START", self.build_f10_start_string())
            .env("VICTORY_DISCORD_PRESENCE", if self.discord_presence { "1" } else { "0" })
            .env("VICTORY_SKIP_INTRO", if self.skip_intro { "1" } else { "0" })
            .env("VICTORY_NO_AUTO_DEPS", "1")
            .env("LARP_OVERLAY_THEME", "suicide")
            .env("LARP_DATA_DIR", data_dir)
            .env("VODKA_DATA_DIR", data_dir)
            .env("LARP_CACHE_DIR", cache_dir)
            .env("LARP_THIN_BOOST", "highest")
            .env("LARP_THIN_REWRITE_BOOST", "1");

        let dlss_dir = rt_root.join("dlss");
        if dlss_dir.is_dir() {
            c.env("BOGDY_DLSS_PATH", dlss_dir);
        }
        if !self.resolution.trim().is_empty() {
            c.env("BOGDY_RESOLUTION", self.resolution.trim());
        }
        if self.ray_tracing == "off" {
            if self.rt_true_off {
                c.env("BOGDY_RT", "off").env("VICTORY_RT_TRUE_OFF", "1");
            } else {
                c.env("BOGDY_RT", "hardware").env("BOGDY_RT_PRESET", "off");
            }
        } else {
            c.env("BOGDY_RT", "hardware");
        }
        if self.vram_profile == VramProfile::Vram8Gb {
            c.env("BOGDY_KEPT_MIPS_MB", "512")
                .env("BOGDY_VRAM_TARGET_PCT", "85");
        }
        if !self.svicide_menu_f2 {
            c.env("BOGDY_NO_MODS", "1");
        }
        Ok(c)
    }

    pub fn build_command_with_log(&self, prepare_only: bool) -> Result<(Command, String, PathBuf), String> {
        let game_path = PathBuf::from(self.game_exe.trim());
        if self.game_exe.trim().is_empty() || !game_path.is_file() {
            return Err("Selecciona un archivo game_scarlett_master.exe válido.".into());
        }
        let game_dir = match game_path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        let _ = self.sync_all_ini_targets(game_dir);

        let data_dir = self.effective_data_dir();
        let cache_dir = self.effective_cache_dir();
        let logs_dir = self.logs_dir();
        let _ = fs::create_dir_all(&data_dir);
        let _ = fs::create_dir_all(&cache_dir);
        let _ = fs::create_dir_all(&logs_dir);

        let mode_lbl = if prepare_only { "prepare" } else { "runtime" };
        let runtime_log = logs_dir.join(format!("{}-{}.log", unix_ts(), mode_lbl));

        let skip_runner_check = cfg!(target_os = "windows")
            && matches!(
                self.backend,
                EngineBackend::SvicideRuntime | EngineBackend::SvicideHybrid
            );
        let runner = self.runner_script_path();
        if !skip_runner_check && !runner.is_file() {
            return Err(format!(
                "No se encontró el ejecutable/script del motor en {}",
                runner.display()
            ));
        }

        let mut cmd = match self.backend {
            EngineBackend::SvicideRuntime | EngineBackend::SvicideHybrid => {
                #[cfg(target_os = "windows")]
                {
                    self.build_windows_engine_cmd(
                        prepare_only,
                        &game_path,
                        game_dir,
                        &data_dir,
                        &cache_dir,
                        &runtime_log,
                    )?
                }
                #[cfg(not(target_os = "windows"))]
                {
                    match self.backend {
                        EngineBackend::SvicideRuntime => {
                            let rt_root = PathBuf::from(self.svicide_runtime_dir.trim());
                            let mut c = Command::new("bash");
                            c.current_dir(&rt_root).arg(&runner);
                            if prepare_only {
                                c.arg("--prepare");
                            }
                            if !self.skip_intro {
                                c.arg("--intro");
                            }
                            c.args(["--console", &self.console_profile]).arg(game_dir);
                            c.env("VICTORY_GAME_DIR", game_dir)
                                .env("VICTORY_LINUX_DATA", &data_dir)
                                .env("VICTORY_LINUX_CACHE", &cache_dir)
                                .env("VICTORY_PICTURE_MODE", &self.console_profile)
                                .env("VICTORY_LAUNCHER_SWITCHES", self.build_launcher_switches())
                                .env("VICTORY_F10_START", self.build_f10_start_string())
                                .env("VICTORY_DISCORD_PRESENCE", if self.discord_presence { "1" } else { "0" })
                                .env("VICTORY_SKIP_INTRO", if self.skip_intro { "1" } else { "0" })
                                .env("VICTORY_NO_AUTO_DEPS", "1")
                                .env("BOGDY_PROMPTS", &self.prompts)
                                .env("BOGDY_PANEL_SCALE", format!("{:.2}", self.panel_scale))
                                .env("BOGDY_DS_TRIGGERS", (self.ds_triggers as u8).to_string())
                                .env("BOGDY_DS_HAPTICS", (self.ds_haptics as u8).to_string())
                                .env("BOGDY_DS_LIGHTBAR", (self.ds_lightbar as u8).to_string())
                                .env("BOGDY_MNK", (self.mnk_enabled as u8).to_string())
                                .env("BOGDY_CORE_THREADS", "main")
                                .env("LARP_OVERLAY_THEME", "suicide")
                                .env("LARP_DATA_DIR", &data_dir)
                                .env("VODKA_DATA_DIR", &data_dir)
                                .env("LARP_CACHE_DIR", &cache_dir)
                                .env("LARP_THIN_BOOST", "highest")
                                .env("LARP_THIN_REWRITE_BOOST", "1")
                                .env("BOGDY_DISPLAY_MODE", &self.display_mode);
                            if !self.svicide_menu_f2 {
                                c.env("BOGDY_NO_MODS", "1");
                            }
                            if self.rt_true_off && self.ray_tracing == "off" {
                                c.env("VICTORY_RT_TRUE_OFF", "1");
                            }
                            c
                        }
                        EngineBackend::SvicideHybrid => {
                            let home = env::var("HOME").unwrap_or_else(|_| ".".into());
                            let base_dir = PathBuf::from(&home).join("src/svicide");
                            let mut c = Command::new("bash");
                            c.current_dir(&base_dir)
                                .env("WINEPREFIX", format!("{home}/.local/share/wineprefixes/svicide"))
                                .arg(&runner);
                            if prepare_only {
                                c.arg("--prepare").arg("balanced").arg(&game_path);
                            } else {
                                c.arg(&game_path)
                                    .arg("--")
                                    .args(["--console", &self.console_profile]);
                            }
                            c
                        }
                        EngineBackend::OrigLarp => unreachable!(),
                    }
                }
            }
            EngineBackend::OrigLarp => {
                let bin_dir = PathBuf::from(self.larp_bin_dir.trim());
                let stream_mb = match self.vram_profile {
                    VramProfile::Vram8Gb => "5200",
                    VramProfile::Vram12Gb => "10240",
                    VramProfile::Unlimited => "16384",
                };
                let mut larp_args = vec!["run".to_string(), game_path.display().to_string()];
                if !prepare_only {
                    larp_args.push("--execute".into());
                }
                if self.console_profile == "series-s" {
                    larp_args.extend(["--console".into(), "series-s".into()]);
                }
                if self.vram_profile != VramProfile::Unlimited {
                    larp_args.extend(["--stream-budget".into(), stream_mb.into()]);
                }
                larp_args.push("--".into());
                if self.skip_intro {
                    larp_args.push("-skipToIIS".into());
                }
                #[cfg(target_os = "windows")]
                let c = {
                    let mut c = Command::new(&runner);
                    c.current_dir(&bin_dir).args(&larp_args);
                    apply_no_window(&mut c);
                    c
                };
                #[cfg(not(target_os = "windows"))]
                let c = {
                    let home = env::var("HOME").unwrap_or_else(|_| ".".into());
                    let mut c = Command::new("umu-run");
                    c.current_dir(&bin_dir)
                        .arg(&runner)
                        .args(&larp_args)
                        .env("WINEPREFIX", format!("{home}/.local/share/wineprefixes/larp-orig"))
                        .env("PROTONPATH", "Proton - Experimental");
                    c
                };
                c
            }
        };

        #[cfg(target_os = "linux")]
        {
            cmd.env("AMD_VULKAN_ICD", "RADV");
            cmd.env("MESA_SHADER_CACHE_MAX_SIZE", "10G");
            if self.radv_gpl {
                cmd.env("RADV_PERFTEST", "gpl");
            }
        }

        for pair in self.extra_env.split_whitespace() {
            if let Some((k, v)) = pair.split_once('=') {
                if !k.is_empty() {
                    cmd.env(k, v);
                }
            }
        }

        let prog = cmd.get_program().to_string_lossy().into_owned();
        let args: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        let cwd = cmd
            .get_current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| ".".into());
        let cmd_desc = format!("cwd={cwd} | {prog} {}", args.join(" "));

        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        Ok((cmd, cmd_desc, runtime_log))
    }
}
