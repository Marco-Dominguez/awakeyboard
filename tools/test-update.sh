#!/bin/sh
# Prueba el reemplazo de la app: acepta un paquete del mismo certificado y rechaza los demás.
set -e
cd "$(dirname "$0")/.."
./build.sh >/dev/null 2>&1
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT

# package <carpeta> <versión> <firma>
package() {
    mkdir -p "$dir/$1"
    ditto "${TMPDIR:-/tmp}/awakeyboard-build/awakeyboard.app" "$dir/$1/awakeyboard.app"
    plutil -replace CFBundleShortVersionString -string "$2" "$dir/$1/awakeyboard.app/Contents/Info.plist"
    codesign --force --sign "$3" "$dir/$1/awakeyboard.app" 2>/dev/null
    ditto -ck --norsrc --keepParent "$dir/$1/awakeyboard.app" "$dir/$1.zip"
}
# expect <paquete> <versión que debe quedar instalada>
expect() {
    ZIP="$dir/$1.zip" WORK="$dir/work-$1" APP="$dir/installed/awakeyboard.app" \
        cargo test -q replaces_the_app -- --ignored --nocapture 2>/dev/null | grep -E 'Ok|Err'
    got=$(plutil -extract CFBundleShortVersionString raw "$dir/installed/awakeyboard.app/Contents/Info.plist")
    [ "$got" = "$2" ] || { echo "FALLA $1: quedó $got, se esperaba $2"; exit 1; }
    [ "$(ls -A "$dir/installed")" = awakeyboard.app ] || { echo "FALLA $1: quedaron restos"; exit 1; }
    codesign --verify --strict "$dir/installed/awakeyboard.app"
}

package installed 0.0.1 awakeyboard
package good 9.9.9 awakeyboard
package forged 9.9.10 -
cp "$dir/good.zip" "$dir/broken.zip" && dd if=/dev/zero of="$dir/broken.zip" bs=1024 count=40 conv=notrunc 2>/dev/null

expect forged 0.0.1
expect broken 0.0.1
expect good 9.9.9
echo "Actualizador: bien"
