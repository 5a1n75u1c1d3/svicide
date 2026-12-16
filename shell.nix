{ pkgs ? import <nixpkgs> {} }:
pkgs.mkShell {
  buildInputs = with pkgs; [
    cargo-xwin
    directx-shader-compiler
    llvmPackages.clang
    llvmPackages.bintools
    llvmPackages.lld
    rustup
    gcc
    pkg-config
    wayland
    libxkbcommon
    libGL
    libx11
    libxcursor
    libxrandr
    libxi
  ];

  shellHook = ''
    export RUSTUP_HOME="''${RUSTUP_HOME:-$HOME/.rustup}"
    export CARGO_HOME="''${CARGO_HOME:-$HOME/.cargo}"
    export PATH="$CARGO_HOME/bin:$PATH"
    export DXC="$(command -v dxc)"
  '';
}
