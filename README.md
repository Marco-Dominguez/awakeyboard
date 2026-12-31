# <img src="assets/icon.png" width="40" align="top" alt=""> awakeyboard

App de barra de menús para macOS que simula actividad del mouse para que Teams, y otras apps parecidas, no te marquen como ausente.

- Enciéndela por 15 min a 12 h, hasta una hora concreta o sin límite.
- Se pausa sola cuando usas la Mac y sigue cuando la dejas. Ignora los toques accidentales.
- Horario semanal, lista de apps que deben estar abiertas y apagado con batería baja.
- No lee lo que escribes: solo cuenta cuántas pulsaciones hubo.
- Se conecta a internet solo para buscar actualizaciones en GitHub, y puedes desactivarlo.

Requiere macOS 13 o posterior y un procesador Apple Silicon.

## Instalar

Con [Homebrew](https://brew.sh):

```sh
brew tap marco-dominguez/awakeyboard https://github.com/Marco-Dominguez/awakeyboard
brew trust --cask marco-dominguez/awakeyboard/awakeyboard
brew install --cask marco-dominguez/awakeyboard/awakeyboard
```

O descarga el `.zip` de la [última versión](https://github.com/Marco-Dominguez/awakeyboard/releases/latest) y mueve la app a Aplicaciones.

La app no está notarizada por Apple. Si macOS no deja abrirla, ve a **Ajustes del Sistema > Privacidad y seguridad** y elige **Abrir de todos modos**.

La primera vez, awakeyboard te pide el permiso de **Accesibilidad**, necesario para mover el cursor: pulsa **Abrir ajustes de Accesibilidad…** y activa awakeyboard en la lista.

## Compilar

Con [Rust](https://rustup.rs) y las herramientas de línea de comandos de Xcode:

```sh
./build.sh install
cargo test
```

Las compilaciones propias llevan una firma local: funcionan, pero no se actualizan solas y macOS vuelve a pedir el permiso cada vez que cambian.

## Publicar una versión

Hace falta el certificado `awakeyboard` en el llavero; las actualizaciones que no lo lleven se rechazan.

1. Sube `version` en `Cargo.toml`.
2. Ejecuta `tools/test-update.sh` y `./build.sh release`, que crea el `.zip` en `target/` y actualiza el cask.
3. Publica en GitHub una versión `vX.Y.Z` con ese `.zip`.
4. Haz commit y push de los cambios.

## Licencia

[MIT](LICENSE)
