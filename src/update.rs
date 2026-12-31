//! Actualizaciones desde las versiones publicadas en GitHub. Bloquea: llamar fuera del hilo principal.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const RELEASES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");
const APP: &str = "awakeyboard.app";

pub type Version = (u32, u32, u32);

/// Solo acepta `v1.2.3`: el resultado termina en una dirección de descarga.
fn parse(tag: &str) -> Option<Version> {
    let mut parts = tag.trim().strip_prefix('v').unwrap_or(tag.trim()).split('.').map(|part| part.parse().ok());
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

pub fn current() -> Version {
    parse(env!("CARGO_PKG_VERSION")).expect("versión de Cargo.toml")
}

pub fn text((major, minor, patch): Version) -> String {
    format!("{major}.{minor}.{patch}")
}

fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program).args(args).output().map_err(|error| error.to_string())?;
    if output.status.success() {
        // codesign escribe parte de su respuesta en stderr.
        Ok(String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr))
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

fn curl(args: &[&str]) -> Result<String, String> {
    let common = ["--proto", "=https", "-fsSL", "--connect-timeout", "15", "--max-time", "300"];
    run("/usr/bin/curl", &[&common, args].concat()).map_err(|_| "No se pudo conectar con GitHub.".to_string())
}

/// Versión publicada más reciente; `None` si todavía no hay ninguna.
pub fn latest() -> Result<Option<Version>, String> {
    // GitHub redirige a /releases/tag/vX.Y.Z; así no hace falta su API ni leer JSON.
    let url = curl(&["-o", "/dev/null", "-w", "%{url_effective}", &format!("{RELEASES}/latest")])?;
    Ok(url.rsplit_once("/tag/").and_then(|(_, tag)| parse(tag)))
}

/// Condición que debe cumplir una versión nueva: mismo identificador y mismo certificado que esta.
fn requirement(app: &Path) -> Result<String, String> {
    let output = run("/usr/bin/codesign", &["-d", "-r-", &app.to_string_lossy()])?;
    output
        .lines()
        .find_map(|line| line.trim_start_matches("# ").strip_prefix("designated => "))
        .filter(|requirement| requirement.contains("certificate"))
        .map(str::to_string)
        .ok_or_else(|| "Esta copia no está firmada con el certificado oficial; descarga la app desde GitHub.".to_string())
}

pub fn install(version: Version, app: &Path) -> Result<(), String> {
    let work = std::env::temp_dir().join(format!("awakeyboard-update-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir(&work).map_err(|error| error.to_string())?;
    let zip = work.join("app.zip");
    let version = text(version);
    let result = curl(&[
        "-o",
        &zip.to_string_lossy(),
        &format!("{RELEASES}/download/v{version}/awakeyboard-{version}.zip"),
    ])
    .and_then(|_| replace(&zip, &work, app));
    let _ = fs::remove_dir_all(&work);
    result
}

/// Verifica el paquete y lo pone en el lugar de `app`; si algo falla, `app` queda como estaba.
fn replace(zip: &Path, work: &Path, app: &Path) -> Result<(), String> {
    let requirement = requirement(app)?;
    run("/usr/bin/ditto", &["-xk", &zip.to_string_lossy(), &work.to_string_lossy()])?;
    let new = work.join(APP);

    // Se copia junto a la app para que el cambio final sea un simple renombrado.
    let beside = |suffix: &str| -> PathBuf { app.with_file_name(format!(".{APP}.{suffix}")) };
    let (staged, backup) = (beside("new"), beside("old"));
    let _ = fs::remove_dir_all(&staged);
    let result = run("/usr/bin/ditto", &[&new.to_string_lossy(), &staged.to_string_lossy()])
        .map_err(|_| format!("No se puede escribir en {}.", app.parent().unwrap_or(app).display()))
        .and_then(|_| {
            run("/usr/bin/codesign", &["--verify", "--strict", &format!("-R={requirement}"), &staged.to_string_lossy()])
                .map_err(|_| "La actualización no está firmada por el autor; no se instaló.".to_string())
        })
        .and_then(|_| {
            let _ = fs::remove_dir_all(&backup);
            fs::rename(app, &backup).map_err(|error| error.to_string())?;
            fs::rename(&staged, app).map_err(|error| {
                let _ = fs::rename(&backup, app);
                error.to_string()
            })
        });
    let _ = fs::remove_dir_all(&staged);
    if result.is_ok() {
        let _ = fs::remove_dir_all(&backup);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_versions_are_accepted() {
        assert_eq!(parse("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse("0.10.0"), Some((0, 10, 0)));
        for bad in ["", "v1.2", "v1.2.3.4", "v1.2.3-beta", "v1.2.x", "../v1.2.3"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert!(parse("v0.10.0") > parse("v0.9.9"));
    }

    /// Lo ejecuta tools/test-update.sh con paquetes firmados de verdad.
    #[test]
    #[ignore]
    fn replaces_the_app() {
        let path = |name: &str| PathBuf::from(std::env::var(name).expect(name));
        let work = path("WORK");
        fs::create_dir_all(&work).unwrap();
        println!("{:?}", replace(&path("ZIP"), &work, &path("APP")));
    }
}
