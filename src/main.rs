#![windows_subsystem = "windows"]

mod control;
mod hardware;
mod icono;
mod inicio;

use hardware::Aviso;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use control::{Ajustes, Perfil, Regulador, Ventilador, VEL_MAX};
use std::{path::PathBuf, sync::mpsc, time::{Duration, Instant}};

slint::include_modules!();

const INTERVALO: Duration = Duration::from_millis(1500);
/// Ritmo en la bandeja con el perfil Automático, cuando no hay nada que decidir.
const REPOSO: Duration = Duration::from_secs(5);
static VISIBLE: AtomicBool = AtomicBool::new(true);

#[derive(Clone, Default, Debug)]
struct Estado {
    cpu: Option<i32>,
    gpu: Option<i32>,
    frenado: bool,
    velocidad: Option<u8>,
    refuerzo: Option<u8>,
    error: String,
}

fn ruta_ajustes() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("ControlVentiladores").join("ajustes.txt")
}

fn guardar(a: Ajustes) -> std::io::Result<()> {
    let r = ruta_ajustes();
    std::fs::create_dir_all(r.parent().unwrap())?;
    std::fs::write(r, a.a_texto())
}

/// Vigila las temperaturas y mueve los ventiladores hasta recibir `None`.
/// Al salir, `Ventilador` devuelve el control a la BIOS.
fn vigilar(rx: mpsc::Receiver<Option<Ajustes>>, mut ajustes: Ajustes, mut avisar: impl FnMut(Estado)) -> Result<(), String> {
    let mut vent = Ventilador::nuevo(hardware::Ec::nuevo()?)?;
    let cpu = hardware::Cpu::nuevo()?;
    let gpu = hardware::Gpu::nueva();
    let mut reg = Regulador::default();
    let mut fallos = 0;
    loop {
        let ciclo = Instant::now();
        let c = cpu.leer();
        // Consultar la GPU puede impedir que se apague para ahorrar energía: solo si hace falta.
        let en_reposo = ajustes.perfil == Perfil::Automatico && !VISIBLE.load(Relaxed);
        let g = if en_reposo { None } else { gpu.as_ref().and_then(|g| g.leer()) };
        let mut e = Estado { cpu: c.map(|c| c.0), gpu: g, frenado: c.is_some_and(|c| c.1), ..Default::default() };
        let objetivo = reg.decidir(&ajustes, e.cpu, g, ciclo);
        match vent.aplicar(objetivo) {
            Ok(()) => fallos = 0,
            Err(m) => {
                fallos += 1;
                if fallos >= 3 {
                    let _ = vent.automatico();
                    return Err(format!("{m}. Se dejó el control a la BIOS; vuelve a abrir el programa."));
                }
            }
        }
        if e.cpu.is_none() && ajustes.perfil != Perfil::Automatico {
            e.error = "No se puede leer la temperatura de la CPU.".into();
        }
        e.refuerzo = objetivo;
        e.velocidad = vent.velocidad();
        avisar(e);
        let intervalo = if en_reposo { REPOSO } else { INTERVALO };
        match rx.recv_timeout(intervalo.saturating_sub(ciclo.elapsed())) {
            Ok(Some(a)) => ajustes = a,
            Ok(None) => return Ok(()),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

fn mostrar(ui: &App, e: Estado) {
    let grados = |t: Option<i32>| t.map_or("--".into(), |t| format!("{t} °C"));
    ui.set_cpu(grados(e.cpu).into());
    ui.set_cpu_nivel(e.cpu.unwrap_or(0) as f32 / 100.0);
    ui.set_frenado(e.frenado);
    ui.set_gpu(grados(e.gpu).into());
    ui.set_gpu_nivel(e.gpu.unwrap_or(0) as f32 / 100.0);
    let nivel = e.velocidad.unwrap_or(0) as f32 / VEL_MAX as f32;
    ui.set_velocidad(e.velocidad.map_or("--".into(), |_| format!("{:.0} %", nivel * 100.0)).into());
    ui.set_velocidad_nivel(nivel);
    let modo = match (e.velocidad, e.refuerzo) {
        (None, _) => "Sin datos".into(),
        (Some(v), Some(_)) => format!("Refuerzo activo (nivel {v})"),
        (Some(v), None) => format!("Control de la BIOS (nivel {v})"),
    };
    ui.set_modo(modo.into());
    ui.set_error(e.error.into());
}

fn resumen(e: &Estado) -> String {
    if !e.error.is_empty() {
        return "Ejekat: necesita atención".into();
    }
    let mut s = "Ejekat".to_string();
    if let Some(t) = e.cpu {
        s += &format!("\nCPU {t} °C");
    }
    if let Some(t) = e.gpu {
        s += &format!("\nGPU {t} °C");
    }
    if let Some(v) = e.velocidad {
        s += &format!("\nVentiladores {:.0} %", v as f32 / VEL_MAX as f32 * 100.0);
    }
    s
}

fn abrir(ui: &App) {
    VISIBLE.store(true, Relaxed);
    let _ = ui.show();
    ui.window().set_minimized(false);
    hardware::traer_al_frente("Ejekat");
}

fn leer_ui(ui: &App) -> Ajustes {
    Ajustes {
        perfil: Perfil::desde_indice(ui.get_perfil()),
        cpu: ui.get_umbral_cpu(),
        gpu: ui.get_umbral_gpu(),
        velocidad: ui.get_velocidad_propia().clamp(0, 255) as u8,
    }
    .validar()
}

fn crear_ui(a: Ajustes) -> Result<App, slint::PlatformError> {
    let ui = App::new()?;
    let px = icono::dibujar(64);
    ui.set_icono(slint::Image::from_rgba8(slint::SharedPixelBuffer::clone_from_slice(&px, 64, 64)));
    ui.set_perfil(a.perfil as i32);
    ui.set_umbral_cpu(a.cpu);
    ui.set_umbral_gpu(a.gpu);
    ui.set_velocidad_propia(a.velocidad as i32);
    Ok(ui)
}

/// `--prueba archivo`: 15 s en Máximo y 15 s en Automático con el mismo código de la app.
fn prueba(archivo: &str) -> Result<(), String> {
    use std::io::Write;
    let mut f = std::fs::File::create(archivo).map_err(|e| e.to_string())?;
    let (tx, rx) = mpsc::channel();
    let maximo = Ajustes { perfil: Perfil::Maximo, ..Default::default() };
    let hilo = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(15));
        let _ = tx.send(Some(Ajustes::default()));
        std::thread::sleep(Duration::from_secs(15));
    });
    let r = vigilar(rx, maximo, |e| {
        let _ = writeln!(f, "{e:?}");
    });
    let _ = hilo.join();
    let _ = writeln!(f, "resultado: {r:?}");
    r
}

/// `--demo salida.bmp perfil`: pinta la ventana con datos de ejemplo, sin tocar el equipo.
#[cfg(debug_assertions)]
fn demo(archivo: String, perfil: i32) -> Result<(), slint::PlatformError> {
    let ui = crear_ui(Ajustes { perfil: Perfil::desde_indice(perfil), ..Default::default() })?;
    mostrar(&ui, Estado { cpu: Some(84), gpu: Some(61), frenado: false, velocidad: Some(53), refuerzo: Some(53), error: String::new() });
    let d = ui.as_weak();
    slint::Timer::single_shot(Duration::from_millis(1500), move || {
        let ui = d.unwrap();
        if let Ok(b) = ui.window().take_snapshot() {
            let (w, h) = (b.width(), b.height());
            let mut o = b"BM".to_vec();
            for v in [54 + w * h * 4, 0, 54, 40, w, (-(h as i32)) as u32, 0x0020_0001, 0, 0, 0, 0, 0, 0] {
                o.extend(v.to_le_bytes());
            }
            for p in b.as_slice() {
                o.extend([p.b, p.g, p.r, p.a]);
            }
            let _ = std::fs::write(archivo, o);
        }
        let _ = slint::quit_event_loop();
    });
    ui.run()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(debug_assertions)]
    if let [a, f, p] = args.as_slice() {
        if a == "--demo" {
            return Ok(demo(f.clone(), p.parse()?)?);
        }
    }
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        // Los usa el instalador.
        ["--inicio", "si"] => return Ok(inicio::cambiar(true)?),
        ["--inicio", "no"] => return Ok(inicio::cambiar(false)?),
        ["--salir"] => {
            return if hardware::cerrar_otra() { Ok(()) } else { Err("Ejekat sigue abierto".into()) };
        }
        _ => {}
    }
    if !hardware::es_administrador() {
        // Desde un acceso directo: muestra la copia abierta o arranca la tarea, que no
        // necesita preguntar. Solo si no hay ninguna de las dos se pide permiso.
        if Aviso::Mostrar.enviar() {
            return Ok(());
        }
        if args.is_empty() && inicio::lanzar() {
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(8) {
                std::thread::sleep(Duration::from_millis(150));
                if Aviso::Mostrar.enviar() {
                    return Ok(());
                }
            }
        }
        hardware::reabrir_como_administrador(&args.join(" "));
        return Ok(());
    }
    if !hardware::instancia_unica() {
        Aviso::Mostrar.enviar();
        return Ok(());
    }
    if let [a, f] = args.as_slice() {
        if a == "--prueba" {
            return Ok(prueba(f)?);
        }
    }
    let oculto = args.iter().any(|a| a == "--bandeja");

    let ajustes = std::fs::read_to_string(ruta_ajustes()).map(|t| Ajustes::desde_texto(&t)).unwrap_or_default();
    let ui = crear_ui(ajustes)?;
    ui.set_inicio(inicio::activo());
    let bandeja = Bandeja::new()?;
    bandeja.set_icono(ui.get_icono());
    bandeja.set_perfil(ui.get_perfil());

    VISIBLE.store(!oculto, Relaxed);
    let (tx, rx) = mpsc::channel();
    let (d, b) = (ui.as_weak(), bandeja.as_weak());
    let hilo = std::thread::spawn(move || {
        let (d2, b2) = (d.clone(), b.clone());
        let publicar = move |e: Estado| {
            let b = b2.clone();
            let _ = d2.upgrade_in_event_loop(move |ui| {
                if let Some(b) = b.upgrade() {
                    b.set_resumen(resumen(&e).into());
                }
                mostrar(&ui, e);
            });
        };
        if let Err(m) = vigilar(rx, ajustes, publicar.clone()) {
            publicar(Estado { error: m, ..Default::default() });
        }
    });

    let (d, b, envio) = (ui.as_weak(), bandeja.as_weak(), tx.clone());
    ui.on_ajustes_cambiados(move || {
        let ui = d.unwrap();
        let a = leer_ui(&ui);
        if let Some(b) = b.upgrade() {
            b.set_perfil(a.perfil as i32);
        }
        let _ = envio.send(Some(a));
        if let Err(e) = guardar(a) {
            ui.set_error(format!("No se pudieron guardar los ajustes: {e}").into());
        }
    });
    let d = ui.as_weak();
    ui.on_inicio_cambiado(move |si| {
        let ui = d.unwrap();
        if let Err(e) = inicio::cambiar(si) {
            ui.set_error(e.into());
            ui.set_inicio(inicio::activo());
        }
    });
    // La X solo esconde la ventana; Ejekat sigue en la bandeja.
    ui.window().on_close_requested(|| {
        VISIBLE.store(false, Relaxed);
        slint::CloseRequestResponse::HideWindow
    });

    let d = ui.as_weak();
    bandeja.on_abrir(move || abrir(&d.unwrap()));
    let d = ui.as_weak();
    bandeja.on_elegir(move |i| {
        let ui = d.unwrap();
        ui.set_perfil(i);
        ui.invoke_ajustes_cambiados();
    });
    bandeja.on_salir(|| {
        let _ = slint::quit_event_loop();
    });
    let d = ui.as_weak();
    Aviso::Mostrar.escuchar(move || {
        let _ = d.upgrade_in_event_loop(|ui| abrir(&ui));
    });
    Aviso::Salir.escuchar(|| {
        let _ = slint::invoke_from_event_loop(|| {
            let _ = slint::quit_event_loop();
        });
    });

    if !oculto {
        ui.show()?;
    }
    let r = slint::run_event_loop_until_quit();
    // El hilo restaura el modo automático antes de terminar.
    let _ = tx.send(None);
    let _ = hilo.join();
    Ok(r?)
}
