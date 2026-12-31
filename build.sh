#!/bin/sh
# ./build.sh          compila y firma la app en una carpeta temporal
# ./build.sh install  además la copia a /Applications
# ./build.sh release  además crea target/awakeyboard-X.Y.Z.zip y actualiza el cask
set -e
cd "$(dirname "$0")"
export MACOSX_DEPLOYMENT_TARGET=13.0
cargo build --release
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)

# Fuera del proyecto: iCloud agrega a los paquetes atributos que invalidan la firma.
app="${TMPDIR:-/tmp}/awakeyboard-build/awakeyboard.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp -X target/release/awakeyboard "$app/Contents/MacOS/"
cp -X assets/awakeyboard.icns "$app/Contents/Resources/"
cp -X Info.plist "$app/Contents/"
plutil -insert CFBundleShortVersionString -string "$version" "$app/Contents/Info.plist"
plutil -insert CFBundleVersion -string "$version" "$app/Contents/Info.plist"

# El certificado mantiene el permiso de Accesibilidad entre versiones y es lo que comprueba
# el actualizador. Sin él (otro equipo) la firma es local: funciona, pero no se actualiza sola.
identity=awakeyboard
security find-certificate -c "$identity" >/dev/null 2>&1 || identity=-
codesign --force --sign "$identity" "$app"
codesign --verify --strict "$app"

case "$1" in
install)
    rm -rf /Applications/awakeyboard.app
    ditto "$app" /Applications/awakeyboard.app
    app=/Applications/awakeyboard.app
    ;;
release)
    if [ "$identity" = - ]; then
        echo "Falta el certificado awakeyboard: una versión sin él rompería las actualizaciones." >&2
        exit 1
    fi
    app="target/awakeyboard-$version.zip"
    rm -f "$app"
    ditto -ck --norsrc --keepParent "${TMPDIR:-/tmp}/awakeyboard-build/awakeyboard.app" "$app"
    sha=$(shasum -a 256 "$app" | cut -d' ' -f1)
    sed -i '' -e "s/^  version .*/  version \"$version\"/" -e "s/^  sha256 .*/  sha256 \"$sha\"/" Casks/awakeyboard.rb
    ;;
esac
echo "Listo: $app $version (firma: $identity)"
