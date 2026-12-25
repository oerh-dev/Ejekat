//! Acceso real al equipo: EC y sensor del CPU por PawnIO, GPU por NVML.
use crate::control::{Puerto, REG_MODO, REG_PEDIDA};
use libloading::Library;
use std::{ffi::c_void, ptr, time::{Duration, Instant}};

const MODULO_EC: &[u8] = include_bytes!("../modulos/LpcACPIEC.bin");
const MODULO_MSR: &[u8] = include_bytes!("../modulos/IntelMSR.bin");
const PLACA: &str = "8741";

type Abrir = unsafe extern "system" fn(*mut *mut c_void) -> i32;
type Cargar = unsafe extern "system" fn(*mut c_void, *const u8, usize) -> i32;
type Ejecutar = unsafe extern "system" fn(*mut c_void, *const u8, *const u64, usize, *mut u64, usize, *mut usize) -> i32;
type Cerrar = unsafe extern "system" fn(*mut c_void) -> i32;

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(attr: *const c_void, dueno: i32, nombre: *const u16) -> *mut c_void;
    fn WaitForSingleObject(h: *mut c_void, ms: u32) -> u32;
    fn ReleaseMutex(h: *mut c_void) -> i32;
    fn CloseHandle(h: *mut c_void) -> i32;
    fn GetLastError() -> u32;
    fn OpenMutexW(acceso: u32, heredar: i32, nombre: *const u16) -> *mut c_void;
    fn CreateEventW(attr: *const c_void, manual: i32, inicial: i32, nombre: *const u16) -> *mut c_void;
    fn SetEvent(h: *mut c_void) -> i32;
    fn OpenEventW(acceso: u32, heredar: i32, nombre: *const u16) -> *mut c_void;
}
#[link(name = "user32")]
extern "system" {
    fn FindWindowW(clase: *const u16, titulo: *const u16) -> *mut c_void;
    fn SetForegroundWindow(h: *mut c_void) -> i32;
    fn AllowSetForegroundWindow(pid: u32) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
    fn ShellExecuteW(v: *mut c_void, verbo: *const u16, archivo: *const u16, args: *const u16, dir: *const u16, ver: i32) -> isize;
}
#[link(name = "advapi32")]
extern "system" {
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl: *const u16, rev: u32, sd: *mut *mut c_void, tam: *mut u32) -> i32;
    fn RegGetValueW(k: isize, sub: *const u16, val: *const u16, flags: u32, tipo: *mut u32, datos: *mut c_void, tam: *mut u32) -> i32;
}

fn ancho(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Devuelve `false` si ya hay otra copia abierta. El mutex vive hasta que termina el proceso.
pub fn instancia_unica() -> bool {
    unsafe {
        let h = CreateMutexW(ptr::null(), 0, ancho(INSTANCIA).as_ptr());
        !h.is_null() && GetLastError() != 183
    }
}

const INSTANCIA: &str = "Global\\EjekatInstancia";

/// Avisos entre copias del programa.
#[derive(Clone, Copy)]
pub enum Aviso {
    Mostrar,
    Salir,
}

impl Aviso {
    fn nombre(self) -> Vec<u16> {
        ancho(match self {
            Aviso::Mostrar => "Global\\EjekatMostrar",
            Aviso::Salir => "Global\\EjekatSalir",
        })
    }
    fn evento(self) -> *mut c_void {
        #[repr(C)]
        struct Atributos {
            tam: u32,
            sd: *mut c_void,
            heredar: i32,
        }
        let mut a = Atributos { tam: std::mem::size_of::<Atributos>() as u32, sd: ptr::null_mut(), heredar: 0 };
        unsafe {
            // Pedir que se muestre la ventana es inofensivo: se permite sin ser administrador.
            // Cerrar Ejekat, en cambio, queda con los permisos por defecto.
            if matches!(self, Aviso::Mostrar) {
                let sddl = ancho("D:(A;;GA;;;BA)(A;;GA;;;SY)(A;;0x100002;;;IU)S:(ML;;NW;;;ME)");
                ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), 1, &mut a.sd, ptr::null_mut());
            }
            let attr = if a.sd.is_null() { ptr::null() } else { (&raw const a).cast() };
            CreateEventW(attr, 0, 0, self.nombre().as_ptr())
        }
    }
    /// `false` si no hay ninguna copia abierta que lo reciba.
    pub fn enviar(self) -> bool {
        unsafe {
            let h = OpenEventW(2, 0, self.nombre().as_ptr());
            if h.is_null() {
                return false;
            }
            AllowSetForegroundWindow(u32::MAX);
            let r = SetEvent(h) != 0;
            CloseHandle(h);
            r
        }
    }
    /// Llama a `f` cada vez que otra copia envía este aviso.
    pub fn escuchar(self, f: impl Fn() + Send + 'static) {
        std::thread::spawn(move || {
            let h = self.evento();
            while !h.is_null() && unsafe { WaitForSingleObject(h, u32::MAX) } == 0 {
                f();
            }
        });
    }
}

pub fn es_administrador() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

/// Vuelve a abrir el programa pidiendo permiso de administrador.
pub fn reabrir_como_administrador(args: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let exe = ancho(&exe.to_string_lossy());
    unsafe { ShellExecuteW(ptr::null_mut(), ancho("runas").as_ptr(), exe.as_ptr(), ancho(args).as_ptr(), ptr::null(), 1) > 32 }
}

fn abierta() -> bool {
    unsafe {
        let h = OpenMutexW(0x0010_0000, 0, ancho(INSTANCIA).as_ptr());
        !h.is_null() && CloseHandle(h) != 0
    }
}

/// Pide a la copia abierta que se cierre y espera a que devuelva los ventiladores.
pub fn cerrar_otra() -> bool {
    let t = Instant::now();
    while abierta() {
        if t.elapsed() > Duration::from_secs(12) {
            return false;
        }
        Aviso::Salir.enviar();
        std::thread::sleep(Duration::from_millis(300));
    }
    true
}

pub fn traer_al_frente(titulo: &str) {
    unsafe {
        let h = FindWindowW(ptr::null(), ancho(titulo).as_ptr());
        if !h.is_null() {
            SetForegroundWindow(h);
        }
    }
}

fn comprobar_placa() -> Result<(), String> {
    let mut buf = [0u16; 64];
    let mut tam = 128u32;
    let r = unsafe {
        RegGetValueW(0x8000_0002u32 as i32 as isize, ancho("HARDWARE\\DESCRIPTION\\System\\BIOS").as_ptr(),
            ancho("BaseBoardProduct").as_ptr(), 2, ptr::null_mut(), buf.as_mut_ptr().cast(), &mut tam)
    };
    let placa = String::from_utf16_lossy(&buf);
    let placa = placa.trim_end_matches('\0').trim();
    if r == 0 && placa == PLACA {
        Ok(())
    } else {
        Err(format!("Este programa solo funciona en la placa HP {PLACA}; se detectó \"{placa}\""))
    }
}

struct Modulo {
    h: *mut c_void,
    ejecutar: Ejecutar,
    cerrar: Cerrar,
    _lib: Library,
}

impl Modulo {
    fn nuevo(blob: &[u8]) -> Result<Self, String> {
        let falta = "Falta el controlador PawnIO. Vuelve a ejecutar el instalador.";
        unsafe {
            let lib = Library::new("C:\\Program Files\\PawnIO\\PawnIOLib.dll").map_err(|_| falta)?;
            let abrir = *lib.get::<Abrir>(b"pawnio_open\0").map_err(|_| falta)?;
            let cargar = *lib.get::<Cargar>(b"pawnio_load\0").map_err(|_| falta)?;
            let ejecutar = *lib.get::<Ejecutar>(b"pawnio_execute\0").map_err(|_| falta)?;
            let cerrar = *lib.get::<Cerrar>(b"pawnio_close\0").map_err(|_| falta)?;
            let mut h = ptr::null_mut();
            let r = abrir(&mut h);
            if r < 0 {
                return Err(format!("No se pudo abrir PawnIO (0x{r:08X}). Abre el programa como administrador."));
            }
            let m = Self { h, ejecutar, cerrar, _lib: lib };
            let r = cargar(h, blob.as_ptr(), blob.len());
            if r < 0 {
                return Err(format!("PawnIO rechazó el módulo (0x{r:08X})"));
            }
            Ok(m)
        }
    }

    /// `nombre` debe terminar en `\0`.
    fn llamar(&self, nombre: &'static [u8], entrada: &[u64], salida: &mut [u64]) -> bool {
        debug_assert_eq!(nombre.last(), Some(&0));
        let mut n = 0usize;
        unsafe {
            (self.ejecutar)(self.h, nombre.as_ptr(), entrada.as_ptr(), entrada.len(), salida.as_mut_ptr(), salida.len(), &mut n) >= 0
        }
    }
}

impl Drop for Modulo {
    fn drop(&mut self) {
        unsafe { (self.cerrar)(self.h) };
    }
}

pub struct Ec {
    modulo: Modulo,
    mutex: *mut c_void,
}

const DATOS: u64 = 0x62;
const ORDEN: u64 = 0x66;

impl Ec {
    pub fn nuevo() -> Result<Self, String> {
        comprobar_placa()?;
        let modulo = Modulo::nuevo(MODULO_EC)?;
        // Mismo mutex que usan HWiNFO y otros programas para no pisarse.
        let mutex = unsafe { CreateMutexW(ptr::null(), 0, ancho("Global\\Access_EC").as_ptr()) };
        if mutex.is_null() {
            return Err("No se pudo reservar el acceso al controlador".into());
        }
        Ok(Self { modulo, mutex })
    }

    fn entrar(&self, puerto: u64) -> Option<u8> {
        let mut o = [0u64];
        self.modulo.llamar(b"ioctl_pio_read\0", &[puerto], &mut o).then_some(o[0] as u8)
    }
    fn sacar(&self, puerto: u64, v: u8) -> Option<()> {
        self.modulo.llamar(b"ioctl_pio_write\0", &[puerto, v as u64], &mut []).then_some(())
    }
    fn esperar(&self, bit: u8, activo: bool) -> Option<()> {
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(50) {
            if (self.entrar(ORDEN)? & bit != 0) == activo {
                return Some(());
            }
        }
        None
    }
    fn con_mutex<T>(&self, f: impl FnOnce() -> Option<T>) -> Option<T> {
        // 0 = obtenido, 0x80 = abandonado por otro programa (también es nuestro)
        if !matches!(unsafe { WaitForSingleObject(self.mutex, 500) }, 0 | 0x80) {
            return None;
        }
        let r = f();
        unsafe { ReleaseMutex(self.mutex) };
        r
    }
    fn iniciar(&self, orden: u8, reg: u8) -> Option<()> {
        self.esperar(1, false)?;
        self.esperar(2, false)?;
        self.sacar(ORDEN, orden)?;
        self.esperar(2, false)?;
        self.sacar(DATOS, reg)
    }
}

impl Puerto for Ec {
    fn leer(&self, reg: u8) -> Option<u8> {
        for _ in 0..8 {
            let v = self.con_mutex(|| {
                self.iniciar(0x80, reg)?;
                self.esperar(1, true)?;
                self.entrar(DATOS)
            });
            if v.is_some() {
                return v;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        None
    }

    fn escribir(&self, reg: u8, valor: u8) -> bool {
        // Barrera final: nada fuera de estos dos registros se escribe nunca.
        if reg != REG_MODO && reg != REG_PEDIDA {
            return false;
        }
        self.con_mutex(|| {
            self.iniciar(0x81, reg)?;
            self.esperar(2, false)?;
            self.sacar(DATOS, valor)?;
            self.esperar(2, false)
        })
        .is_some()
    }
}

impl Drop for Ec {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.mutex) };
    }
}

pub struct Cpu {
    modulo: Modulo,
    limite: i32,
}

impl Cpu {
    pub fn nuevo() -> Result<Self, String> {
        let mut c = Self { modulo: Modulo::nuevo(MODULO_MSR)?, limite: 100 };
        if let Some(v) = c.msr(0x1A2) {
            let t = ((v >> 16) & 0xFF) as i32;
            if (80..=110).contains(&t) {
                c.limite = t;
            }
        }
        Ok(c)
    }
    fn msr(&self, n: u64) -> Option<u64> {
        let mut o = [0u64];
        self.modulo.llamar(b"ioctl_read_msr\0", &[n], &mut o).then_some(o[0])
    }
    /// Temperatura y si el CPU se está frenando por calor en este momento.
    pub fn leer(&self) -> Option<(i32, bool)> {
        let v = self.msr(0x1B1)?;
        let t = self.limite - ((v >> 16) & 0x7F) as i32;
        (1..=125).contains(&t).then_some((t, v & 1 != 0))
    }
}

type Dispositivo = *mut c_void;
pub struct Gpu {
    temperatura: unsafe extern "C" fn(Dispositivo, u32, *mut u32) -> i32,
    dispositivo: Dispositivo,
    _lib: Library,
}

impl Gpu {
    pub fn nueva() -> Option<Self> {
        unsafe {
            let lib = Library::new("C:\\Windows\\System32\\nvml.dll").ok()?;
            let init = *lib.get::<unsafe extern "C" fn() -> i32>(b"nvmlInit_v2\0").ok()?;
            let por_indice = *lib
                .get::<unsafe extern "C" fn(u32, *mut Dispositivo) -> i32>(b"nvmlDeviceGetHandleByIndex_v2\0")
                .ok()?;
            let temperatura = *lib.get(b"nvmlDeviceGetTemperature\0").ok()?;
            let mut d = ptr::null_mut();
            (init() == 0 && por_indice(0, &mut d) == 0).then_some(Self { temperatura, dispositivo: d, _lib: lib })
        }
    }
    pub fn leer(&self) -> Option<i32> {
        let mut t = 0;
        (unsafe { (self.temperatura)(self.dispositivo, 0, &mut t) } == 0 && t < 130).then_some(t as i32)
    }
}
