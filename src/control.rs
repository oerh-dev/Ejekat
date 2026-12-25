//! Reglas de los perfiles y control seguro del ventilador. No depende del hardware.
use std::time::{Duration, Instant};

/// Registros del EC, con los nombres que les da la BIOS de la placa 8741.
pub const REG_MODO: u8 = 15; // el bit 3 (FNSW) activa el control manual
pub const REG_VELOCIDAD: u8 = 17; // FRPM
pub const REG_PEDIDA: u8 = 20; // FWPM
const BIT_MANUAL: u8 = 8;
const PEDIDA_AUTO: u8 = 255;

/// Máximo que usa la BIOS por su cuenta. Nunca fijamos una velocidad menor.
pub const VEL_BIOS: u8 = 42;
/// Tope probado en este equipo.
pub const VEL_MAX: u8 = 53;

/// Grados que debe bajar la temperatura, y durante cuánto, antes de reducir.
const HISTERESIS: i32 = 8;
const ESPERA_BAJAR: Duration = Duration::from_secs(20);

pub trait Puerto {
    fn leer(&self, reg: u8) -> Option<u8>;
    fn escribir(&self, reg: u8, valor: u8) -> bool;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Perfil {
    Automatico,
    Equilibrado,
    Rendimiento,
    Maximo,
    Personalizado,
}

impl Perfil {
    pub fn desde_indice(i: i32) -> Self {
        match i {
            1 => Self::Equilibrado,
            2 => Self::Rendimiento,
            3 => Self::Maximo,
            4 => Self::Personalizado,
            _ => Self::Automatico,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ajustes {
    pub perfil: Perfil,
    pub cpu: i32,
    pub gpu: i32,
    pub velocidad: u8,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self { perfil: Perfil::Automatico, cpu: 75, gpu: 65, velocidad: VEL_MAX }
    }
}

impl Ajustes {
    pub fn validar(mut self) -> Self {
        self.cpu = self.cpu.clamp(50, 95);
        self.gpu = self.gpu.clamp(45, 85);
        self.velocidad = self.velocidad.clamp(VEL_BIOS, VEL_MAX);
        self
    }
    pub fn a_texto(self) -> String {
        format!("perfil={}\ncpu={}\ngpu={}\nvelocidad={}\n", self.perfil as i32, self.cpu, self.gpu, self.velocidad)
    }
    pub fn desde_texto(t: &str) -> Self {
        let mut a = Self::default();
        for (k, v) in t.lines().filter_map(|l| l.split_once('=')) {
            let Ok(n) = v.trim().parse::<i32>() else { continue };
            match k.trim() {
                "perfil" => a.perfil = Perfil::desde_indice(n),
                "cpu" => a.cpu = n,
                "gpu" => a.gpu = n,
                "velocidad" => a.velocidad = n.clamp(0, 255) as u8,
                _ => {}
            }
        }
        a.validar()
    }
}

/// Velocidad manual que pide el perfil; `None` deja el control a la BIOS.
fn deseada(a: &Ajustes, cpu: Option<i32>, gpu: Option<i32>) -> Option<u8> {
    // (umbral CPU, umbral GPU, velocidad)
    let tramos: &[(i32, i32, u8)] = match a.perfil {
        Perfil::Automatico => return None,
        Perfil::Maximo => return Some(VEL_MAX),
        Perfil::Equilibrado => &[(80, 70, 46), (88, 76, 50), (93, 80, VEL_MAX)],
        Perfil::Rendimiento => &[(65, 58, 46), (75, 66, 50), (83, 73, VEL_MAX)],
        Perfil::Personalizado => &[(a.cpu, a.gpu, a.velocidad)],
    };
    // Sin temperatura de CPU no se puede decidir: manda la BIOS.
    let cpu = cpu?;
    tramos
        .iter()
        .filter(|(c, g, _)| cpu >= *c || gpu.is_some_and(|t| t >= *g))
        .map(|t| t.2)
        .max()
}

/// Sube al instante y baja solo cuando el equipo lleva un rato más frío.
#[derive(Default)]
pub struct Regulador {
    actual: Option<u8>,
    ajustes: Option<Ajustes>,
    frio_desde: Option<Instant>,
}

impl Regulador {
    pub fn decidir(&mut self, a: &Ajustes, cpu: Option<i32>, gpu: Option<i32>, ahora: Instant) -> Option<u8> {
        let nueva = deseada(a, cpu, gpu);
        if self.ajustes != Some(*a) || cpu.is_none() || nueva >= self.actual {
            self.ajustes = Some(*a);
            self.actual = nueva;
            self.frio_desde = None;
            return self.actual;
        }
        let con_margen = deseada(a, cpu.map(|t| t + HISTERESIS), gpu.map(|t| t + HISTERESIS));
        if con_margen < self.actual {
            let desde = *self.frio_desde.get_or_insert(ahora);
            if ahora.duration_since(desde) >= ESPERA_BAJAR {
                self.actual = con_margen;
                self.frio_desde = None;
            }
        } else {
            self.frio_desde = None;
        }
        self.actual
    }
}

/// Dueño del control manual. Al destruirse devuelve los ventiladores a la BIOS.
pub struct Ventilador<P: Puerto> {
    puerto: P,
    modo_original: u8,
    manual: bool,
}

impl<P: Puerto> Ventilador<P> {
    pub fn nuevo(puerto: P) -> Result<Self, String> {
        let modo = puerto.leer(REG_MODO).ok_or("No se pudo leer el controlador de ventiladores")?;
        if puerto.leer(REG_MODO) != Some(modo) {
            return Err("Las lecturas del controlador no son estables".into());
        }
        // Si quedó en manual por un cierre inesperado, se recupera el modo automático.
        let mut v = Self { puerto, modo_original: modo & !BIT_MANUAL, manual: modo & BIT_MANUAL != 0 };
        v.automatico()?;
        Ok(v)
    }

    pub fn velocidad(&self) -> Option<u8> {
        self.puerto.leer(REG_VELOCIDAD)
    }

    pub fn aplicar(&mut self, v: Option<u8>) -> Result<(), String> {
        let Some(v) = v else { return self.automatico() };
        let v = v.clamp(VEL_BIOS, VEL_MAX);
        self.manual = true;
        // Primero la velocidad y después el modo, para no pasar por un valor bajo.
        self.fijar(REG_PEDIDA, v)?;
        self.fijar(REG_MODO, self.modo_original | BIT_MANUAL)
    }

    pub fn automatico(&mut self) -> Result<(), String> {
        if !self.manual {
            return Ok(());
        }
        self.fijar(REG_MODO, self.modo_original)?;
        self.fijar(REG_PEDIDA, PEDIDA_AUTO)?;
        self.manual = false;
        Ok(())
    }

    /// Escribe solo si hace falta y comprueba el resultado.
    fn fijar(&self, reg: u8, valor: u8) -> Result<(), String> {
        for _ in 0..6 {
            if self.puerto.leer(reg) == Some(valor) {
                return Ok(());
            }
            self.puerto.escribir(reg, valor);
            std::thread::sleep(Duration::from_millis(if cfg!(test) { 0 } else { 40 }));
        }
        if self.puerto.leer(reg) == Some(valor) {
            return Ok(());
        }
        Err(format!("El controlador no aceptó el cambio (registro {reg})"))
    }
}

impl<P: Puerto> Drop for Ventilador<P> {
    fn drop(&mut self) {
        let _ = self.automatico();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    #[derive(Clone)]
    struct Falso(Rc<RefCell<([u8; 256], Vec<(u8, u8)>)>>);
    impl Falso {
        fn nuevo(modo: u8) -> Self {
            let mut r = [0; 256];
            r[15] = modo;
            r[20] = 255;
            Self(Rc::new(RefCell::new((r, vec![]))))
        }
        fn reg(&self, r: usize) -> u8 {
            self.0.borrow().0[r]
        }
    }
    impl Puerto for Falso {
        fn leer(&self, r: u8) -> Option<u8> {
            Some(self.0.borrow().0[r as usize])
        }
        fn escribir(&self, r: u8, v: u8) -> bool {
            let mut s = self.0.borrow_mut();
            s.0[r as usize] = v;
            s.1.push((r, v));
            true
        }
    }
    fn aj(perfil: Perfil) -> Ajustes {
        Ajustes { perfil, ..Default::default() }
    }

    #[test]
    fn cpu_y_gpu_cuentan_y_gana_la_mayor() {
        let r = aj(Perfil::Rendimiento);
        assert_eq!(deseada(&r, Some(50), Some(50)), None);
        assert_eq!(deseada(&r, Some(90), Some(40)), Some(53));
        assert_eq!(deseada(&r, Some(40), Some(75)), Some(53));
        assert_eq!(deseada(&r, Some(66), Some(67)), Some(50));
        assert_eq!(deseada(&r, Some(66), None), Some(46));
    }

    #[test]
    fn sin_temperatura_manda_la_bios_salvo_en_maximo() {
        assert_eq!(deseada(&aj(Perfil::Rendimiento), None, Some(90)), None);
        assert_eq!(deseada(&aj(Perfil::Maximo), None, None), Some(53));
        assert_eq!(deseada(&aj(Perfil::Automatico), Some(99), Some(99)), None);
    }

    #[test]
    fn sube_al_instante_y_baja_con_espera() {
        let (mut r, a, t) = (Regulador::default(), aj(Perfil::Rendimiento), Instant::now());
        let s = |n| t + Duration::from_secs(n);
        assert_eq!(r.decidir(&a, Some(60), None, s(0)), None);
        assert_eq!(r.decidir(&a, Some(90), None, s(1)), Some(53));
        assert_eq!(r.decidir(&a, Some(80), None, s(2)), Some(53)); // dentro del margen
        assert_eq!(r.decidir(&a, Some(50), None, s(3)), Some(53));
        assert_eq!(r.decidir(&a, Some(50), None, s(10)), Some(53));
        assert_eq!(r.decidir(&a, Some(80), None, s(11)), Some(53)); // reinicia la espera
        assert_eq!(r.decidir(&a, Some(50), None, s(24)), Some(53));
        assert_eq!(r.decidir(&a, Some(50), None, s(44)), None);
    }

    #[test]
    fn cambiar_de_perfil_es_inmediato() {
        let (mut r, t) = (Regulador::default(), Instant::now());
        assert_eq!(r.decidir(&aj(Perfil::Maximo), Some(40), None, t), Some(53));
        assert_eq!(r.decidir(&aj(Perfil::Automatico), Some(40), None, t), None);
    }

    #[test]
    fn limita_velocidad_y_ordena_escrituras() {
        let p = Falso::nuevo(1);
        let mut v = Ventilador::nuevo(p.clone()).unwrap();
        v.aplicar(Some(200)).unwrap();
        assert_eq!((p.reg(20), p.reg(15)), (53, 9));
        assert_eq!(p.0.borrow().1, vec![(20, 53), (15, 9)]);
        v.aplicar(Some(3)).unwrap();
        assert_eq!(p.reg(20), 42);
    }

    #[test]
    fn restaura_al_cerrar_y_tras_un_panico() {
        let p = Falso::nuevo(5);
        {
            let mut v = Ventilador::nuevo(p.clone()).unwrap();
            v.aplicar(Some(53)).unwrap();
        }
        assert_eq!((p.reg(15), p.reg(20)), (5, 255));
        let q = p.clone();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let mut v = Ventilador::nuevo(q).unwrap();
            v.aplicar(Some(53)).unwrap();
            panic!("prueba");
        }));
        assert_eq!((p.reg(15), p.reg(20)), (5, 255));
    }

    #[test]
    fn recupera_un_cierre_inesperado() {
        let p = Falso::nuevo(9);
        let _v = Ventilador::nuevo(p.clone()).unwrap();
        assert_eq!((p.reg(15), p.reg(20)), (1, 255));
    }

    #[test]
    fn en_automatico_no_escribe_nada() {
        let p = Falso::nuevo(1);
        let mut v = Ventilador::nuevo(p.clone()).unwrap();
        v.aplicar(None).unwrap();
        drop(v);
        assert!(p.0.borrow().1.is_empty());
    }

    #[test]
    fn ajustes_se_guardan_y_validan() {
        let a = Ajustes { perfil: Perfil::Personalizado, cpu: 70, gpu: 60, velocidad: 48 };
        assert_eq!(Ajustes::desde_texto(&a.a_texto()), a);
        let m = Ajustes::desde_texto("perfil=99\ncpu=500\nvelocidad=0\nbasura");
        assert_eq!((m.perfil, m.cpu, m.velocidad), (Perfil::Automatico, 95, 42));
    }
}
