#!/bin/sh
# Installs or updates ripen on macOS and Linux:
#
#   curl -fsSL https://github.com/yusifaliyevpro/ripen/releases/latest/download/install.sh | sh
#
# RIPEN_INSTALL   the folder for ripen. By default the one it is in already, or ~/.local/bin
# RIPEN_VERSION   a version such as 2.1.0. By default the latest one
set -eu

fail() {
  echo "ripen: $*" >&2
  exit 1
}

download() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$1" -o "$2"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$2" "$1"
  else
    fail "curl or wget is needed to download it."
  fi || fail "$1 can't be downloaded."
}

checksum() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1"
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1"
  else
    fail "sha256sum or shasum is needed to check the download."
  fi | cut -d ' ' -f 1
}

# The folder of a ripen that was downloaded before. Package managers only have links or small scripts there.
existing() {
  path=$(command -v ripen 2>/dev/null) || return 0
  case "$path" in
    */.cargo/bin/* | *node_modules*) return 0 ;;
    /*) ;;
    *) return 0 ;;
  esac
  if [ ! -L "$path" ] && [ "$(wc -c <"$path")" -gt 1000000 ]; then dirname "$path"; fi
}

# Everything is in a function, so that nothing happens if only a part of this file arrives.
main() {
  case "$(uname -s)" in
    Darwin) os=darwin ;;
    Linux) os=linux ;;
    *) fail "there is no build for $(uname -s). On Windows, use install.ps1 in PowerShell." ;;
  esac
  case "$(uname -m)" in
    x86_64 | amd64) cpu=x64 ;;
    arm64 | aarch64) cpu=arm64 ;;
    *) fail "there is no build for $(uname -m)." ;;
  esac
  # A shell that runs translated on Apple silicon says x86_64.
  if [ "$os" = darwin ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then cpu=arm64; fi

  releases=${RIPEN_RELEASES:-https://github.com/yusifaliyevpro/ripen/releases}
  if [ -n "${RIPEN_VERSION:-}" ]; then from="$releases/download/v${RIPEN_VERSION#v}"; else from="$releases/latest/download"; fi
  archive="ripen-$os-$cpu.tar.gz"
  folder=${RIPEN_INSTALL:-$(existing)}
  folder=${folder:-$HOME/.local/bin}

  temporary=$(mktemp -d)
  trap 'rm -rf "$temporary"' EXIT
  echo "Downloading ripen for $os-$cpu"
  download "$from/$archive" "$temporary/$archive"
  download "$from/SHA256SUMS" "$temporary/SHA256SUMS"
  expected=$(sed -n "s/^\([0-9a-f]\{64\}\) [ *]$archive\$/\1/p" "$temporary/SHA256SUMS")
  if [ -z "$expected" ] || [ "$(checksum "$temporary/$archive")" != "$expected" ]; then
    fail "the checksum of the download is wrong. Nothing was installed."
  fi

  tar -xzf "$temporary/$archive" -C "$temporary"
  chmod 755 "$temporary/ripen"
  version=$("$temporary/ripen" --version) || fail "the program doesn't run on this system. Nothing was installed."
  # Moved into place in one step, so that a running ripen isn't disturbed.
  { mkdir -p "$folder" && cp "$temporary/ripen" "$folder/.ripen-new" && mv -f "$folder/.ripen-new" "$folder/ripen"; } ||
    fail "$folder can't be written. Choose another folder with RIPEN_INSTALL."
  echo "ripen $version is in $folder"

  case ":$PATH:" in
    *":$folder:"*)
      found=$(command -v ripen)
      if [ "$found" != "$folder/ripen" ]; then echo "Another ripen comes first in your PATH: $found"; fi
      ;;
    *)
      echo "Add it to your PATH, for example in ~/.profile or ~/.zshrc:"
      echo "  export PATH=\"$folder:\$PATH\""
      ;;
  esac
}

main
