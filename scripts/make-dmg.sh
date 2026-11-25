#!/usr/bin/env bash
# Build mind.app and a drag-to-install DMG on macOS. No Apple Developer
# account or signing is involved.
#
#   scripts/make-dmg.sh               # build for this Mac's architecture
#   scripts/make-dmg.sh --universal   # Apple Silicon + Intel in one app
#   scripts/make-dmg.sh --adhoc       # also add an ad-hoc signature (see below)
#   scripts/make-dmg.sh --skip-build  # package the existing release binary
#
# Output: dist/mind.app and dist/mind-<version>.dmg
#
# --adhoc runs `codesign --sign -`, which needs no account or certificate. It
# is optional: on Apple Silicon the Rust linker already ad-hoc signs the
# binary, which is all macOS needs to run it. Use it if a downloaded copy
# reports that mind "is damaged".
set -euo pipefail

usage() { sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; }

UNIVERSAL=0
ADHOC=0
BUILD=1
for arg in "$@"; do
  case "$arg" in
    --universal) UNIVERSAL=1 ;;
    --adhoc) ADHOC=1 ;;
    --skip-build) BUILD=0 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $arg" >&2; usage >&2; exit 2 ;;
  esac
done

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if [ "$(uname)" != "Darwin" ] && [ -z "${MIND_PACKAGING_TEST:-}" ]; then
  echo "This script builds a macOS app and must run on macOS." >&2
  exit 1
fi
for tool in hdiutil sips iconutil plutil; do
  command -v "$tool" >/dev/null || { echo "Missing $tool (part of macOS)." >&2; exit 1; }
done

VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)"
[ -n "$VERSION" ] || { echo "Could not read the version from Cargo.toml." >&2; exit 1; }

DIST="$ROOT/dist"
APP="$DIST/mind.app"
DMG="$DIST/mind-$VERSION.dmg"
STAGE="$DIST/dmg/mind"

step() { printf '\n==> %s\n' "$1"; }

# ---- build ------------------------------------------------------------------
if [ "$UNIVERSAL" = 1 ]; then
  BIN="$ROOT/target/universal/mind"
  if [ "$BUILD" = 1 ]; then
    step "Building mind $VERSION for Apple Silicon and Intel"
    rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
    cargo build --release --target aarch64-apple-darwin
    cargo build --release --target x86_64-apple-darwin
    mkdir -p "$(dirname "$BIN")"
    lipo -create -output "$BIN" \
      target/aarch64-apple-darwin/release/mind \
      target/x86_64-apple-darwin/release/mind
  fi
else
  BIN="$ROOT/target/release/mind"
  if [ "$BUILD" = 1 ]; then
    step "Building mind $VERSION"
    cargo build --release
  fi
fi
[ -x "$BIN" ] || { echo "No binary at $BIN. Run without --skip-build." >&2; exit 1; }

# ---- app bundle ---------------------------------------------------------------
step "Assembling mind.app"
rm -rf "$APP" "$DIST/dmg" "$DMG"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/examples"
cp "$BIN" "$APP/Contents/MacOS/mind"
chmod 755 "$APP/Contents/MacOS/mind"
sed "s/__VERSION__/$VERSION/g" packaging/macos/Info.plist > "$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist" >/dev/null
printf 'APPL????' > "$APP/Contents/PkgInfo"
cp examples/*.mind "$APP/Contents/Resources/examples/"

# Icon: render every size macOS asks for from the 1024 px master.
ICONSET="$(mktemp -d)/mind.iconset"
mkdir -p "$ICONSET"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" assets/icon/mind-1024.png --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "$double" "$double" assets/icon/mind-1024.png --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/mind.icns"
rm -rf "$(dirname "$ICONSET")"

if [ "$ADHOC" = 1 ]; then
  step "Adding an ad-hoc signature (no account involved)"
  codesign --force --deep --sign - "$APP"
fi

# ---- disk image ---------------------------------------------------------------
step "Building $(basename "$DMG")"
mkdir -p "$STAGE/Examples"
ditto "$APP" "$STAGE/mind.app"
ln -s /Applications "$STAGE/Applications"
cp examples/*.mind "$STAGE/Examples/"
cp "packaging/macos/Read Me.txt" "$STAGE/Read Me.txt"
hdiutil create -volname "mind $VERSION" -srcfolder "$STAGE" -fs HFS+ -format UDZO -ov "$DMG" >/dev/null
hdiutil verify "$DMG" >/dev/null
rm -rf "$DIST/dmg"

step "Done"
echo "App:        $APP"
echo "Disk image: $DMG ($(du -h "$DMG" | cut -f1))"
if command -v shasum >/dev/null; then
  echo "SHA-256:    $(shasum -a 256 "$DMG" | cut -d' ' -f1)"
fi
echo
echo "Open the disk image and drag mind to Applications. To install from here instead:"
echo "  ditto \"$APP\" /Applications/mind.app"
