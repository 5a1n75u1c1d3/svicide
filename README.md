# VODKA — AMD RDNA Fork (`v0.7.3-rdna`)

Fork multiplataforma optimizado para **AMD RDNA / RDNA 2 / RDNA 3** en **Windows** y **Linux** (Mesa RADV + Proton/Wine), con lanzador gráfico nativo (`egui`/`rfd`) y gestión estricta de VRAM.

[![Ko-fi](https://img.shields.io/badge/Apoyar%20el%20proyecto-Ko--fi-FF5E5B?logo=ko-fi&logoColor=white)](https://ko-fi.com/suicidio)

## Descargas (`v0.7.3-rdna`)

Descarga los binarios desde **[Releases](https://github.com/5a1n75u1c1d3/vodka-rdna/releases/tag/v0.7.3-rdna)**:

* **Windows (64-bit):** `vodka-v0.7.3-rdna-win64.zip` — incluye `VodkaLauncher.exe`, `vodka.exe`, D3D12 Agility SDK `1.620.2` y `shader-replace/`.
* **Linux (x86_64 AppImage):** `VodkaLauncher-v0.7.3-rdna-x86_64.AppImage` — paquete autocontenido con `VodkaLauncher`, `vodka.exe`, `d3dcompiler_47.dll`, `shader-replace/` y `linux/`.

## Inicio rápido

### Windows (Doble clic)
1. Extrae `vodka-v0.7.3-rdna-win64.zip` en una carpeta con permisos de escritura.
2. Haz doble clic en **`VodkaLauncher.exe`**.
3. Selecciona `game_scarlett_master.exe` con **Examinar...**, elige tu perfil de VRAM (`8 GB (6200 / 1400 MB)`) y pulsa **JUGAR**.

### Linux (AppImage)
1. Instala `umu-launcher` (o Proton/GE-Proton en Steam) y **Mesa RADV** (`AMD_VULKAN_ICD=RADV`).
2. Da permisos y ejecuta el AppImage:

       chmod +x VodkaLauncher-v0.7.3-rdna-x86_64.AppImage
       ./VodkaLauncher-v0.7.3-rdna-x86_64.AppImage

   *(En **NixOS**: `nix-shell -p appimage-run umu-launcher --run 'appimage-run ./VodkaLauncher-v0.7.3-rdna-x86_64.AppImage'`)*
3. Selecciona `game_scarlett_master.exe` con **Examinar...** y pulsa **JUGAR**.

## Controles y parches RDNA

* **`F9` / `F10`:** Monitor de FPS/VRAM y menú de ajustes en tiempo real.
* **Safe Fast-FP (`0x19`) y prepaso de cristales:** Correcciones de shaders y transparencias en GPUs AMD.
* **Presupuesto VRAM 8 GB:** `--card-budget 6200 --stream-budget 1400` y `LARP_ARENA_KEEP=0`.

## Apoyo
Invítame un café en **[ko-fi.com/suicidio](https://ko-fi.com/suicidio)**.

### Linux (AppImage)
1. Instala `umu-launcher` (o Proton/GE-Proton en Steam) y **Mesa RADV** (`AMD_VULKAN_ICD=RADV`).
2. Da permisos y ejecuta el AppImage:

       chmod +x VodkaLauncher-v0.7.3-rdna-x86_64.AppImage
       ./VodkaLauncher-v0.7.3-rdna-x86_64.AppImage

   *(En **NixOS**: `nix-shell -p appimage-run umu-launcher --run 'appimage-run ./VodkaLauncher-v0.7.3-rdna-x86_64.AppImage'`)*
3. Selecciona `game_scarlett_master.exe` con **Examinar...** y pulsa **JUGAR**.

## Controles y parches RDNA

* **`F9` / `F10`:** Monitor de FPS/VRAM y menú de ajustes en tiempo real.
* **Safe Fast-FP (`0x19`) y prepaso de cristales:** Correcciones de shaders y transparencias en GPUs AMD.
* **Presupuesto VRAM 8 GB:** `--card-budget 6200 --stream-budget 1400` y `LARP_ARENA_KEEP=0`.

## Apoyo
Invítame un café en **[ko-fi.com/suicidio](https://ko-fi.com/suicidio)**.

## Release y pruebas rápidas (v0.7.4 RDNA)

El paquete autocontenido `vodka-hybrid-rdna-release.tar.gz` incluye los binarios y archivos necesarios para probar el lanzador enfocado en AMD RDNA (`RADV` / `FSR`):

- `VodkaLauncher-x86_64.AppImage` y `VodkaLauncher-x86_64.squashfs` (deben mantenerse juntos en el mismo directorio para Linux en espacio de usuario sin privilegios de `root`).
- `VodkaLauncher.exe` (binario de Windows / Wine).
- `run.sh`, `gta-vi.png` y `SHA256SUMS`.

### 1. Extraer y verificar integridad

tar -xzf vodka-hybrid-rdna-release.tar.gz
sha256sum -c SHA256SUMS

### 2. Ejecutar en Linux (`RADV`)

chmod +x VodkaLauncher-x86_64.AppImage
AMD_VULKAN_ICD=RADV ./VodkaLauncher-x86_64.AppImage

Si deseas lanzarlo desde el menú de aplicaciones de usuario, crea `~/.local/share/applications/vodka-launcher.desktop` apuntando a `VodkaLauncher-x86_64.AppImage` con `env AMD_VULKAN_ICD=RADV` y el ícono `gta-vi.png`.

### 3. Ejecutar en Windows o Wine

Abre `VodkaLauncher.exe` directamente desde el explorador de archivos o mediante Wine según corresponda a tu entorno.
