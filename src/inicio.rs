//! Inicio con Windows: tarea programada, para arrancar como administrador sin preguntar cada vez.
use std::{os::windows::process::CommandExt, path::Path, process::Command};

const TAREA: &str = "Ejekat";
const SIN_CONSOLA: u32 = 0x0800_0000;

fn schtasks(args: &[&str]) -> Result<(), String> {
    let s = Command::new("C:\\Windows\\System32\\schtasks.exe")
        .args(args)
        .creation_flags(SIN_CONSOLA)
        .output()
        .map_err(|e| e.to_string())?;
    if s.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&s.stderr).trim().to_string())
    }
}

/// Arranca la tarea, que ya tiene permiso de administrador.
pub fn lanzar() -> bool {
    schtasks(&["/Run", "/TN", TAREA]).is_ok()
}

pub fn activo() -> bool {
    schtasks(&["/Query", "/TN", TAREA]).is_ok()
}

fn escapar(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn definicion(exe: &str, usuario: &str) -> String {
    let (exe, usuario) = (escapar(exe), escapar(usuario));
    // Sin límite de tiempo y también con batería: los valores por defecto cerrarían la app.
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Inicia Ejekat, el control de ventiladores.</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{usuario}</UserId><Delay>PT5S</Delay></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{usuario}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>--bandeja</Arguments></Exec></Actions>
</Task>"#
    )
}

/// Una tarea con permisos altos solo debe apuntar a una carpeta que exija administrador para cambiarla.
fn ruta_protegida(exe: &Path) -> bool {
    exe.starts_with("C:\\Program Files")
}

pub fn cambiar(activar: bool) -> Result<(), String> {
    if !activar {
        return if activo() { schtasks(&["/Delete", "/TN", TAREA, "/F"]) } else { Ok(()) };
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if !ruta_protegida(&exe) {
        return Err("Para iniciar con Windows, instala Ejekat con su instalador".into());
    }
    let var = |n| std::env::var(n).map_err(|_| "No se pudo identificar al usuario".to_string());
    let usuario = format!("{}\\{}", var("USERDOMAIN")?, var("USERNAME")?);
    // Junto al ejecutable, que es una carpeta protegida, para que nadie altere el archivo.
    let xml = exe.with_file_name("tarea.xml");
    let mut datos = vec![0xFF, 0xFE];
    datos.extend(definicion(&exe.to_string_lossy(), &usuario).encode_utf16().flat_map(u16::to_le_bytes));
    std::fs::write(&xml, datos).map_err(|e| e.to_string())?;
    let r = schtasks(&["/Create", "/TN", TAREA, "/XML", &xml.to_string_lossy(), "/F"]);
    let _ = std::fs::remove_file(xml);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_desde_archivos_de_programa() {
        assert!(ruta_protegida(Path::new("C:\\Program Files\\Ejekat\\ejekat.exe")));
        assert!(!ruta_protegida(Path::new("C:\\Program Files Falso\\ejekat.exe")));
        assert!(!ruta_protegida(Path::new("C:\\Users\\x\\Desktop\\ejekat.exe")));
    }

    #[test]
    fn la_tarea_escapa_y_arranca_en_la_bandeja() {
        let t = definicion("C:\\A&B\\ejekat.exe", "PC\\yo");
        assert!(t.contains("C:\\A&amp;B\\ejekat.exe</Command><Arguments>--bandeja"));
        assert!(t.contains("<ExecutionTimeLimit>PT0S<") && t.contains("<DisallowStartIfOnBatteries>false<"));
    }
}
