#!/bin/bash
# Installs Taricha on macOS or Linux, or updates it:
#   curl -fsSL https://raw.githubusercontent.com/marcikicnemking/Taricha/main/install.sh | bash
# It downloads the finished program of the newest release. On Linux your password is asked for, as for any package.
set -eu

stop() { echo "$1" >&2; exit 1; }

get() { # name of the file in the release
  echo "Downloading Taricha..."
  curl -fsSL --proto '=https' "https://github.com/marcikicnemking/Taricha/releases/latest/download/$1" -o "$folder/$1" ||
    stop "Couldn't download $1. Are you online, and is there a release for this system?"
}

on_mac() {
  get Taricha-mac.dmg
  echo "Installing..."
  mkdir "$folder/disk"
  hdiutil attach -quiet -nobrowse -readonly -mountpoint "$folder/disk" "$folder/Taricha-mac.dmg"
  mounted=yes
  to=/Applications
  [ -w "$to" ] || { to="$HOME/Applications"; mkdir -p "$to"; }
  # Copied beside the old one first, so a copy that fails doesn't cost the old one.
  rm -rf "$to/.Taricha-new.app"
  cp -R "$folder/disk/Taricha.app" "$to/.Taricha-new.app"
  rm -rf "$to/Taricha.app"
  mv "$to/.Taricha-new.app" "$to/Taricha.app"
  echo "Done. Taricha is in $to."
}

on_linux() {
  [ "$(uname -m)" = x86_64 ] || stop "There is no Taricha for this kind of processor ($(uname -m)) yet."
  root=
  [ "$(id -u)" = 0 ] || root=sudo
  if command -v apt-get >/dev/null; then
    get Taricha-linux.deb
    chmod 755 "$folder" # apt reads it as a user of its own
    $root apt-get install -y "$folder/Taricha-linux.deb"
  elif command -v dnf >/dev/null; then
    get Taricha-linux.rpm
    $root dnf install -y "$folder/Taricha-linux.rpm"
  else
    stop "This script needs apt or dnf (Ubuntu, Debian, Fedora and similar)."
  fi
  echo "Done. Taricha is in your apps."
}

main() { # called in the last line, so half a download does nothing
  mounted=
  folder=$(mktemp -d)
  trap '[ -z "$mounted" ] || hdiutil detach -quiet "$folder/disk" || true; rm -rf "$folder"' EXIT
  case "$(uname -s)" in
    Darwin) on_mac ;;
    Linux) on_linux ;;
    *) stop "This is for macOS and Linux. On Windows, use the line for PowerShell." ;;
  esac
}

main
