#!/usr/bin/env bash
# Lanzador de AETHERIA.
#
# Compila con cargo (rustup) si está disponible. En NixOS:
#   - si falta un compilador de C, lo aporta un nix-shell con gcc;
#   - al ejecutar, añade libX11/libGL al LD_LIBRARY_PATH, porque macroquad
#     las carga dinámicamente en tiempo de ejecución.
set -euo pipefail
cd "$(dirname "$0")"

if command -v cargo >/dev/null 2>&1 && cargo --version >/dev/null 2>&1; then
    if command -v cc >/dev/null 2>&1; then
        cargo build --release
    elif command -v nix-shell >/dev/null 2>&1; then
        # rustup usa `cc` como enlazador; en NixOS se lo damos con gcc.
        nix-shell -p gcc --run 'cargo build --release'
    else
        cargo build --release
    fi
else
    echo "cargo/rustup no está configurado; se usará el toolchain de Nix." >&2
    echo "Sugerencia: rustup default stable" >&2
    if command -v nix-shell >/dev/null 2>&1; then
        nix-shell -p cargo rustc --run 'cargo build --release'
    else
        echo "No se encontró cargo ni nix-shell. Instala Rust (https://rustup.rs) o Nix." >&2
        exit 1
    fi
fi

if [ -e /etc/NIXOS ] && command -v nix-build >/dev/null 2>&1; then
    libs=$(nix-build '<nixpkgs>' -A libX11 -A libGL -A mesa -A libxcursor \
        -A libxrandr -A libxi -A libxkbcommon -A libxcb --no-out-link \
        | sed 's#$#/lib#' | paste -sd:)
    export LD_LIBRARY_PATH="${libs}${LD_LIBRARY_PATH:+:${LD_LIBRARY_PATH}}"
fi

exec ./target/release/voxel-realms
