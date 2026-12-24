#!/usr/bin/env bash
# Sign PhoeCord.app made by `cargo packager` and put the signed copy into the .dmg.
# cargo-packager leaves the bundle without a valid signature, which macOS reports as "PhoeCord is
# damaged and can't be opened". Any whole signature makes it the ordinary "unidentified developer"
# case, with Open Anyway in Privacy & Security.
# With MACOS_SIGN_P12 (base64) and MACOS_SIGN_PASSWORD in the environment the app is signed with
# PhoeCord's own certificate, made by us and known to nobody else: macOS still calls the developer
# unidentified, but every version has the same identity, so a permission the user gave (Full Disk
# Access) stays after an update. Without them the signature is ad hoc, whose identity is the hash of
# that one build. A release must have the certificate; the runs of other branches and forks need not.
# The .dmg is converted to read-write, its app replaced, and converted back. On CI (`CI=true`)
# cargo-packager builds the .dmg without driving Finder, so the volume has no window layout: this
# script puts the saved one in (the background picture and the `.DS_Store` with the icon positions
# and the window size, `assets/installer/dmg-DS_Store`). A .dmg that already has a layout keeps it. Run on macOS after `cargo packager`, before name-files.sh.
# Usage: bash scripts/package/sign-macos.sh [dir]   (default: target/packages)
set -euo pipefail
cd "${1:-target/packages}"
app=PhoeCord.app
[ -d "$app" ] || { echo "no $app in $PWD" >&2; exit 1; }

# The SHA-1 of PhoeCord's signing certificate (public). Another certificate is another app to macOS:
# everyone would have to give the permission again, so a changed one stops the build.
cert=e644322e4655d4f2c9a8547b840ef25589b763f9
identity=-
if [ -n "${MACOS_SIGN_P12:-}" ]; then
  keys="$(mktemp -d)"
  keychain="$keys/phoecord.keychain-db"
  before=()
  while IFS= read -r k; do before+=("$k"); done < <(security list-keychains -d user | sed 's/^ *"//; s/"$//')
  cleanup() {
    security list-keychains -d user -s ${before[@]+"${before[@]}"} || true
    security delete-keychain "$keychain" 2>/dev/null || true
    rm -rf "$keys"
  }
  trap cleanup EXIT
  pass="$(openssl rand -hex 16)"
  security create-keychain -p "$pass" "$keychain"
  security set-keychain-settings -lut 3600 "$keychain"
  security unlock-keychain -p "$pass" "$keychain"
  (umask 077; printf %s "$MACOS_SIGN_P12" | base64 -d > "$keys/sign.p12")
  security import "$keys/sign.p12" -k "$keychain" -P "$MACOS_SIGN_PASSWORD" -T /usr/bin/codesign
  rm -f "$keys/sign.p12"
  # Without this codesign asks for the keychain's password in a window.
  security set-key-partition-list -S apple-tool:,apple: -s -k "$pass" "$keychain" >/dev/null
  security list-keychains -d user -s "$keychain" ${before[@]+"${before[@]}"}
  identity="$cert"
elif [ "${GITHUB_REF_TYPE:-}" = tag ] && [ "${GITHUB_REPOSITORY:-}" = Nanda070/phoecord ]; then
  echo "::error::a release needs MACOS_SIGN_P12: an ad-hoc signature takes away the permission users gave" >&2
  exit 1
fi

# What has to hold for a signed app: whole, and with the certificate, the identity macOS remembers.
check() {
  codesign --verify --deep --strict --verbose=2 "$1"
  if [ "$identity" != - ]; then
    codesign --verify -R="identifier \"dev.phoecord.installer\" and certificate leaf = H\"$cert\"" "$1"
    codesign -d -r- "$1" 2>&1 | grep -i "certificate .*H\"$cert\""
  fi
}

codesign --force --deep --sign "$identity" "$app"
check "$app"

art="$OLDPWD/crates/phoecord-installer-gui/assets/installer"
[ -d "$art" ] || art="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../crates/phoecord-installer-gui/assets/installer" && pwd)"

shopt -s nullglob
for dmg in *.dmg; do
  rw="rw-$$.dmg"
  mnt="$(mktemp -d)"
  hdiutil convert "$dmg" -format UDRW -o "$rw" -quiet
  hdiutil attach "$rw" -mountpoint "$mnt" -nobrowse -noverify -quiet
  rm -rf "$mnt/$app"
  ditto "$app" "$mnt/$app"
  if [ ! -f "$mnt/.DS_Store" ]; then
    mkdir -p "$mnt/.background"
    cp "$art/dmg-background.png" "$mnt/.background/dmg-background.png"
    cp "$art/dmg-DS_Store" "$mnt/.DS_Store"
    chflags hidden "$mnt/.background" "$mnt/.DS_Store"
    echo "gave $dmg its window layout from the saved template"
  fi
  check "$mnt/$app"
  sync
  hdiutil detach "$mnt" -quiet
  rm -f "$dmg"
  hdiutil convert "$rw" -format UDZO -o "$dmg" -quiet
  rm -f "$rw"
  echo "re-signed app in $dmg"
done
