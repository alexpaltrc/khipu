#!/usr/bin/env bash
# Runs when a Claude Code session opens. Only a cloud session (Linux) needs anything: the Rust
# of `rust-toolchain.toml`, with its Windows target, and a resource compiler, so that `cargo wcheck` can
# type-check Khipu there, as the Linux job of `.github/workflows/ci.yml` does. On Windows it does nothing.
[ "$CLAUDE_CODE_REMOTE" = "true" ] || exit 0

if ! command -v rustup >/dev/null 2>&1; then
  echo "rustup no está en esta máquina: no se puede compilar aquí. Empuja la rama y lee el CI."
  exit 0
fi

as_root() { if [ "$(id -u)" = 0 ]; then "$@"; else sudo "$@"; fi; }

# A rustup older than 1.28 installs what the file asks for with `show` instead.
cd "$(dirname "$0")/../.." || exit 0
{ rustup toolchain install || rustup show active-toolchain; } >/dev/null 2>&1 \
  && { command -v llvm-config && command -v clang || { as_root apt-get update -q && as_root apt-get install -yq clang llvm; }; } >/dev/null 2>&1 \
  && {
    echo "export PATH=\"\$PATH:$(llvm-config --bindir)\""
    echo "export CC_x86_64_pc_windows_msvc=clang"
  } >> "${CLAUDE_ENV_FILE:-/dev/null}" \
  && echo "Destino x86_64-pc-windows-msvc listo: usa 'cargo wcheck'. Las pruebas de crates/ corren aquí (cargo test -p khipu-i18n -p khipu-datefmt -p khipu-typing); las de la app, en el CI de Windows." \
  || echo "No se pudo preparar 'cargo wcheck' (hacen falta el destino x86_64-pc-windows-msvc, clang y llvm). Empuja la rama y lee el CI."
exit 0
