#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -x .tools/cargo/bin/cargo ]]; then
  export CARGO_HOME="$PWD/.tools/cargo"
  export RUSTUP_HOME="$PWD/.tools/rustup"
  export PATH="$CARGO_HOME/bin:$PATH"
fi
if [[ "$(uname -s)" == Darwin ]]; then
  # Commands that compile the app need the bundled player libraries.
  case "${1:-}" in
    build|check|clippy|run|test) ./scripts/build-ffmpeg.sh ;;
  esac
  export FFMPEG_DIR="$PWD/.tools/ffmpeg"
  # The FFmpeg bindings read system headers through this compiler.
  export CLANG_PATH=/usr/bin/clang
fi
exec cargo "$@"
