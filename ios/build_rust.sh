#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
OUT_DIR="${SCRIPT_DIR}/build"
mkdir -p "${OUT_DIR}"

if [[ -f "${HOME}/.cargo/env" ]]; then
  # Ensure Xcode GUI builds find rustup/cargo
  source "${HOME}/.cargo/env"
fi

export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-16.0}"

PLATFORM="${PLATFORM_NAME:-iphonesimulator}"
ARCH_LIST="${ARCHS:-${NATIVE_ARCH_ACTUAL:-$(uname -m)}}"
CONFIG="${CONFIGURATION:-Debug}"

if [[ "${PLATFORM}" == "iphoneos" ]]; then
  RUST_TARGET="aarch64-apple-ios"
elif [[ "${ARCH_LIST}" == *"x86_64"* && "${ARCH_LIST}" != *"arm64"* ]]; then
  RUST_TARGET="x86_64-apple-ios"
else
  RUST_TARGET="aarch64-apple-ios-sim"
fi

CARGO_FLAGS=(-p pocketledger-app --lib --crate-type staticlib --target "${RUST_TARGET}")
PROFILE_DIR="debug"
if [[ "${CONFIG}" == "Release" ]]; then
  CARGO_FLAGS+=(--release)
  PROFILE_DIR="release"
fi

echo "Building pocketledger-app for ${RUST_TARGET} (${PROFILE_DIR})..."
cargo rustc --manifest-path "${REPO_ROOT}/Cargo.toml" "${CARGO_FLAGS[@]}"

LIB_SRC="${REPO_ROOT}/target/${RUST_TARGET}/${PROFILE_DIR}/libpocketledger_app.a"
cp -f "${LIB_SRC}" "${OUT_DIR}/libpocketledger_app.a"
echo "Copied ${LIB_SRC} -> ${OUT_DIR}/libpocketledger_app.a"
