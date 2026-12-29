#!/usr/bin/env bash
# 打包 XXL-JOB 插件为 .miyo（运行时 manifest.json + 单文件 index.html + sidecar 可执行文件）。
#
# 复用仓库通用打包脚本与签名机制：
# - 设置 MIYO_PLUGIN_SIGNING_SEED 时自动生成 files 清单并签名；
# - 官方发布设置 MIYO_REQUIRE_SIGNATURE=1，缺少签名私钥时打包失败。
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PLUGIN_DIR="$(cd "$HERE/.." && pwd)"
REPO_ROOT="$(cd "$PLUGIN_DIR/../.." && pwd)"
OUT_DIR="$PLUGIN_DIR/packages"

SKIP_BUILD=0
if [[ "${1:-}" == "--skip-build" ]]; then
  SKIP_BUILD=1
  shift
fi
if [[ $# -gt 1 ]]; then
  echo "用法：plugins/xxl-job/scripts/package.sh [--skip-build] [输出 .miyo]" >&2
  exit 2
fi

if [[ $SKIP_BUILD -eq 0 ]]; then
  (cd "$PLUGIN_DIR/ui" && npm run build)
  # Sidecar 为独立 Cargo workspace；在仓库根构建以复用统一 target/ 缓存。
  (cd "$REPO_ROOT" && cargo build --release --manifest-path "$PLUGIN_DIR/sidecar/Cargo.toml" --bin xxl-job-sidecar)
fi

if [[ ! -f "$PLUGIN_DIR/index.html" ]]; then
  echo "错误：$PLUGIN_DIR/index.html 不存在，请先构建 UI" >&2
  exit 1
fi

HOST_TRIPLE="$(rustc -vV | sed -n 's/^host: //p')"
case "$HOST_TRIPLE" in
  aarch64-apple-darwin) PLATFORM="macos-arm64"; EXE_SUFFIX="" ;;
  x86_64-apple-darwin) PLATFORM="macos-x64"; EXE_SUFFIX="" ;;
  aarch64-unknown-linux-*) PLATFORM="linux-arm64"; EXE_SUFFIX="" ;;
  x86_64-unknown-linux-*) PLATFORM="linux-x64"; EXE_SUFFIX="" ;;
  aarch64-pc-windows-*) PLATFORM="windows-arm64"; EXE_SUFFIX=".exe" ;;
  x86_64-pc-windows-*) PLATFORM="windows-x64"; EXE_SUFFIX=".exe" ;;
  *)
    echo "错误：无法识别的宿主平台 $HOST_TRIPLE（请显式传入目标平台或扩展映射）" >&2
    exit 1
    ;;
esac

SIDECAR_SOURCE="$REPO_ROOT/target/release/xxl-job-sidecar$EXE_SUFFIX"
if [[ ! -x "$SIDECAR_SOURCE" ]]; then
  echo "错误：$SIDECAR_SOURCE 不存在或无执行权限，请先构建 Sidecar" >&2
  exit 1
fi
SIDECAR_REL="bin/xxl-job-sidecar$EXE_SUFFIX"

VERSION="$(cd "$PLUGIN_DIR" && node -p "require('./manifest.json').version")"
OUT="${1:-$OUT_DIR/com.miyo.xxl-job-$VERSION-$PLATFORM.miyo}"
mkdir -p "$(dirname "$OUT")"
OUT="$(cd "$(dirname "$OUT")" && pwd)/$(basename "$OUT")"

STAGE="$(mktemp -d "${TMPDIR:-/tmp}/miyo-xxl-job-plugin.XXXXXX")"
trap 'rm -rf "$STAGE"' EXIT

mkdir -p "$STAGE/bin"
cp "$PLUGIN_DIR/manifest.json" "$PLUGIN_DIR/index.html" "$STAGE/"
cp "$SIDECAR_SOURCE" "$STAGE/$SIDECAR_REL"
(cd "$STAGE" && node -e '
  const fs = require("fs");
  const p = "manifest.json";
  const m = JSON.parse(fs.readFileSync(p, "utf8"));
  m.platforms = [process.argv[1]];
  m.sidecar.executable = process.argv[2];
  fs.writeFileSync(p, JSON.stringify(m, null, 2) + "\n");
' "$PLATFORM" "$SIDECAR_REL")
"$REPO_ROOT/scripts/pack_plugin.sh" "$STAGE" "$OUT"

# 产物内容门禁：只允许运行时的 manifest / index.html / bin 可执行文件。
if tar -tzf "$OUT" | grep -Eq '^\./(ui|sidecar|node_modules|src|dist|tests?)/|\.map$'; then
  echo "错误：插件包包含非运行时文件，请检查 package.sh 暂存目录" >&2
  tar -tzf "$OUT" >&2
  exit 1
fi

echo "XXL-JOB 插件包已生成：${OUT}（${PLATFORM}，含 sidecar ${SIDECAR_REL}，$(du -h "$OUT" | awk '{print $1}')）"
