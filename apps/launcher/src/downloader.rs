use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

#[derive(Debug, Clone)]
pub struct MissingRequirement {
    pub id: &'static str,
    pub label: &'static str,
    pub reason: &'static str,
    pub download_url: &'static str,
    pub destination_rel: &'static str,
}

#[derive(Debug, Clone)]
pub enum DownloadEvent {
    Progress { id: String, downloaded_bytes: u64, total_bytes: Option<u64> },
    Finished { id: String, target_path: PathBuf },
    Failed { id: String, error: String },
}

pub struct DownloaderController {
    pub tx: Sender<DownloadEvent>,
    pub rx: Receiver<DownloadEvent>,
    pub active_id: Option<String>,
    pub progress_text: Option<String>,
}

impl Default for DownloaderController {
    fn default() -> Self { Self::new() }
}

impl DownloaderController {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self { tx, rx, active_id: None, progress_text: None }
    }

    pub fn start_download(&mut self, base_dir: &Path, req: MissingRequirement) {
        if self.active_id.is_some() { return; }
        let id = req.id.to_string();
        let url = req.download_url.to_string();
        let final_path = base_dir.join(req.destination_rel);
        let part_path = final_path.with_extension("part");
        let tx = self.tx.clone();
        self.active_id = Some(id.clone());
        self.progress_text = Some(format!("Iniciando descarga de {}...", req.label));

        thread::spawn(move || {
            if let Some(parent) = final_path.parent() {
                if let Err(e) = fs::create_dir_all(parent) {
                    let _ = tx.send(DownloadEvent::Failed { id, error: format!("No se pudo crear destino: {e}") });
                    return;
                }
            }
            let res: Result<(), String> = (|| {
                let total_bytes = probe_content_length(&url);
                let mut child = Command::new("curl")
                    .args(["-fsSL", &url])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .map_err(|e| format!("Error lanzando curl: {e}"))?;
                let mut stdout = child.stdout.take().ok_or_else(|| "Sin stdout".to_string())?;
                let mut part_file = File::create(&part_path).map_err(|e| format!("Error creando .part: {e}"))?;
                let mut buf = [0u8; 32 * 1024];
                let mut downloaded: u64 = 0;
                loop {
                    let n = stdout.read(&mut buf).map_err(|e| format!("Error leyendo HTTP: {e}"))?;
                    if n == 0 { break; }
                    part_file.write_all(&buf[..n]).map_err(|e| format!("Error escribiendo .part: {e}"))?;
                    downloaded += n as u64;
                    let _ = tx.send(DownloadEvent::Progress { id: id.clone(), downloaded_bytes: downloaded, total_bytes });
                }
                part_file.flush().map_err(|e| format!("Error flush: {e}"))?;
                drop(part_file);
                let status = child.wait().map_err(|e| format!("Error esperando curl: {e}"))?;
                if !status.success() {
                    let mut err_msg = String::new();
                    if let Some(mut se) = child.stderr.take() { let _ = se.read_to_string(&mut err_msg); }
                    let d = err_msg.trim();
                    return Err(if d.is_empty() { format!("Descarga falló ({status})") } else { format!("Descarga falló: {d}") });
                }
                if downloaded == 0 { return Err("Descarga vacía (0 bytes)".to_string()); }
                fs::rename(&part_path, &final_path).map_err(|e| format!("Error moviendo archivo: {e}"))?;
                Ok(())
            })();
            let _ = fs::remove_file(&part_path);
            match res {
                Ok(()) => { let _ = tx.send(DownloadEvent::Finished { id, target_path: final_path }); }
                Err(error) => { let _ = tx.send(DownloadEvent::Failed { id, error }); }
            }
        });
    }

    pub fn poll_events(&mut self, base_dir: &Path, missing_list: &mut Vec<MissingRequirement>) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                DownloadEvent::Progress { id, downloaded_bytes, total_bytes } => {
                    self.progress_text = match total_bytes {
                        Some(t) if t > 0 => Some(format!("Descargando {id}: {:.0}%", ((downloaded_bytes as f64 / t as f64) * 100.0).min(100.0))),
                        _ => Some(format!("Descargando {id}: {downloaded_bytes} bytes")),
                    };
                }
                DownloadEvent::Finished { id, target_path } => {
                    self.active_id = None;
                    self.progress_text = Some(format!("Descarga completada ({id}): {}", target_path.display()));
                    *missing_list = check_missing_requirements(base_dir);
                }
                DownloadEvent::Failed { id, error } => {
                    self.active_id = None;
                    self.progress_text = Some(format!("Error en {id}: {error}"));
                }
            }
        }
    }
}

fn probe_content_length(url: &str) -> Option<u64> {
    let out = Command::new("curl").args(["-fsSLI", "--max-time", "8", url]).stdout(Stdio::piped()).stderr(Stdio::null()).output().ok()?;
    if !out.status.success() { return None; }
    let mut len = None;
    for line in BufReader::new(out.stdout.as_slice()).lines().map_while(Result::ok) {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                if let Ok(n) = v.trim().parse::<u64>() { len = Some(n); }
            }
        }
    }
    len
}

pub fn check_missing_requirements(base_dir: &Path) -> Vec<MissingRequirement> {
    let mut missing = Vec::new();
    if !base_dir.join("d3dcompiler_47.dll").exists() {
        missing.push(MissingRequirement {
            id: "d3dcompiler_47",
            label: "d3dcompiler_47.dll",
            reason: "Necesario para compilar shaders y gráficos en el runtime.",
            download_url: "https://www.nuget.org/api/v2/package/Microsoft.Direct3D.D3D12/1.621.0",
            destination_rel: "d3dcompiler_47.dll",
        });
    }
    missing
}
