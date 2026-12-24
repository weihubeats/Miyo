#!/usr/bin/env bash
# 打包 Kafka 插件为 .miyo（只包含运行时 manifest.json + 单文件 index.html）。
#
# 仓库内的 scripts/pack_plugin.sh 会归档整个目录；Kafka 插件目录同时包含
# Vue 源码与 node_modules，因此先在此暂存运行时文件，再调用通用打包脚本。
# 设置 MIYO_PLUGIN_SIGNING_SEED 时由通用脚本生成 files 清单并签名；
# 官方发布设置 MIYO_REQUIRE_SIGNATURE=1，缺少签名私钥时打包失败。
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
  echo "用法：plugins/kafka/scripts/package.sh [--skip-build] [输出 .miyo]" >&2
  exit 2
fi

if [[ $SKIP_BUILD -eq 0 ]]; then
  (cd "$PLUGIN_DIR/ui" && npm run build)
  # Sidecar 为独立 Cargo workspace；在仓库根构建以复用统一 target/ 缓存。
  (cd "$REPO_ROOT" && cargo build --release --manifest-path "$PLUGIN_DIR/sidecar/Cargo.toml" --bin kafka-sidecar)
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

SIDECAR_SOURCE="$REPO_ROOT/target/release/kafka-sidecar$EXE_SUFFIX"
if [[ ! -x "$SIDECAR_SOURCE" ]]; then
  echo "错误：$SIDECAR_SOURCE 不存在或无执行权限，请先构建 Sidecar" >&2
  exit 1
fi
SIDECAR_REL="bin/kafka-sidecar$EXE_SUFFIX"

# 使用相对路径读取 manifest，避免 Git Bash / Windows 下 Node 不识别
# MSYS 形式的绝对路径。
VERSION="$(cd "$PLUGIN_DIR" && node -p "require('./manifest.json').version")"
OUT="${1:-$OUT_DIR/com.miyo.kafka-$VERSION-$PLATFORM.miyo}"
mkdir -p "$(dirname "$OUT")"
OUT="$(cd "$(dirname "$OUT")" && pwd)/$(basename "$OUT")"

STAGE="$(mktemp -d "${TMPDIR:-/tmp}/miyo-kafka-plugin.XXXXXX")"
trap 'rm -rf "$STAGE"' EXIT

# 运行时包不包含 ui/、sidecar/ 源码、node_modules 或构建缓存；平台声明与
# 可执行文件扩展名按本次构建宿主写入包内 manifest，避免把单平台二进制误
# 标记为全平台。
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

# 产物内容门禁：只允许运行时的 manifest / index.html / bin 可执行文件；
# 防止 UI 源码、node_modules、测试或平台缓存被误打进官方插件包。
if tar -tzf "$OUT" | grep -Eq '^\./(ui|sidecar|node_modules|src|dist|tests?)/|\.map$'; then
  echo "错误：插件包包含非运行时文件，请检查 package.sh 暂存目录" >&2
  tar -tzf "$OUT" >&2
  exit 1
fi

echo "Kafka 插件包已生成：${OUT}（${PLATFORM}，含 sidecar ${SIDECAR_REL}，$(du -h "$OUT" | awk '{print $1}')）"
