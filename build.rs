#[path = "src/icono.rs"]
mod icono;

const MANIFIESTO: &str = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
  </windowsSettings></application>
</assembly>"#;

/// ICO con imágenes BMP de 32 bits.
fn ico() -> Vec<u8> {
    let lados = [16u32, 24, 32, 48, 64, 128, 256];
    let mut cab = vec![0, 0, 1, 0, lados.len() as u8, 0];
    let mut datos = vec![];
    let inicio = 6 + 16 * lados.len();
    for n in lados {
        let px = icono::dibujar(n);
        let mut img = vec![];
        for v in [40, n, n * 2] {
            img.extend(v.to_le_bytes());
        }
        img.extend([1, 0, 32, 0]);
        img.extend([0u8; 24]);
        for y in (0..n).rev() {
            for x in 0..n {
                let i = ((y * n + x) * 4) as usize;
                img.extend([px[i + 2], px[i + 1], px[i], px[i + 3]]);
            }
        }
        img.extend(vec![0u8; (n.div_ceil(32) * 4 * n) as usize]);
        cab.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        cab.extend((img.len() as u32).to_le_bytes());
        cab.extend(((inicio + datos.len()) as u32).to_le_bytes());
        datos.extend(img);
    }
    cab.extend(datos);
    cab
}

fn main() {
    println!("cargo:rerun-if-changed=src/icono.rs");
    slint_build::compile_with_config("ui/app.slint", slint_build::CompilerConfiguration::new().with_style("fluent".into()))
        .expect("error en la interfaz");
    let ruta = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("app.ico");
    std::fs::write(&ruta, ico()).unwrap();
    let mut r = winresource::WindowsResource::new();
    r.set_icon(ruta.to_str().unwrap())
        .set("ProductName", "Ejekat")
        .set("FileDescription", "Ejekat")
        .set_manifest(MANIFIESTO);
    r.compile().expect("error al compilar los recursos");
}
