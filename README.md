# sVIcide

Launcher independiente multiplataforma y capa de traducción/gestión gráfica (`svicide-launcher` y `larp-gpu`) escrita en Rust, orientada a Linux (Vulkan / RADV, presupuestos de VRAM de 8 GB, FSR 3) y Windows.

## Artefactos de distribución

Los binarios precompilados se publican en [GitHub Releases](https://github.com/5a1n75u1c1d3/svicide/releases):

* **Linux (AppImage):** `sVIcide-<versión>-x86_64.AppImage`
* **Linux (Archivo comprimido):** `sVIcide-<versión>-linux-x86_64.tar.gz`
* **Windows (x86_64):** `sVIcide-<versión>-windows-x86_64.zip`
* **Integridad:** `SHA256SUMS`

### Ejecución rápida en Linux

```bash
chmod +x sVIcide-1.0.0-x86_64.AppImage
./sVIcide-1.0.0-x86_64.AppImage
```

En **NixOS**:

```bash
nix-shell -p appimage-run --run 'APPIMAGE_EXTRACT_AND_RUN=1 appimage-run ./sVIcide-1.0.0-x86_64.AppImage'
```

### Verificación de checksums

```bash
sha256sum -c SHA256SUMS
```

## Compilación desde el código fuente

### Requisitos
* Rust (`cargo` y `rustc` en canal estable)
* Para compilación cruzada hacia Windows desde Linux: `mingw-w64` (`x86_64-w64-mingw32-gcc`), `pthreads` y el target `x86_64-pc-windows-gnu`
* Para empaquetado AppImage: `squashfs-tools` (`mksquashfs`) y el runtime Type 2 de AppImage

### Compilación manual con Cargo

```bash
# Binario nativo Linux
cargo build --release --manifest-path apps/launcher/Cargo.toml

# Ejecutable Windows (x86_64-pc-windows-gnu)
cargo build --release --target x86_64-pc-windows-gnu --manifest-path apps/launcher/Cargo.toml
```

### Empaquetado automatizado (NixOS)

El script incluido compila Linux, Windows, genera el AppImage Type 2 y actualiza `SHA256SUMS` en `~/dist-svicide`:

```bash
./build-release.sh 1.0.0
```

## Licencias

* **Código fuente propio:** Distribuido bajo **GNU General Public License v3.0** (`LICENSE`).
* **Componentes de terceros:** Los runtimes o librerías gráficas externas opcionales (Microsoft DirectX / Agility SDK, AMD FidelityFX, Intel XeSS, etc.) no están incluidos en los paquetes GPL-3.0 y conservan sus propias licencias originales. Consulta [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md) para más detalles.
