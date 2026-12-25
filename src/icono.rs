// Dibuja el icono (un ventilador) en RGBA. Lo usan build.rs y la ventana.
pub fn dibujar(n: u32) -> Vec<u8> {
    let mut px = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let mut suma = [0f32; 4];
            for s in 0..16u32 {
                let fx = (x as f32 + ((s % 4) as f32 + 0.5) / 4.0) / n as f32 * 2.0 - 1.0;
                let fy = (y as f32 + ((s / 4) as f32 + 0.5) / 4.0) / n as f32 * 2.0 - 1.0;
                let c = muestra(fx, fy);
                for i in 0..3 {
                    suma[i] += c[i] * c[3];
                }
                suma[3] += c[3];
            }
            for i in 0..3 {
                px.push(if suma[3] > 0.0 { (suma[i] / suma[3]) as u8 } else { 0 });
            }
            px.push((suma[3] / 16.0 * 255.0) as u8);
        }
    }
    px
}

fn muestra(x: f32, y: f32) -> [f32; 4] {
    // Cuadrado redondeado azul
    let (qx, qy) = ((x.abs() - 0.52).max(0.0), (y.abs() - 0.52).max(0.0));
    if qx.hypot(qy) > 0.42 {
        return [0.0; 4];
    }
    let r = x.hypot(y);
    let mut blanco = r < 0.15;
    if (0.2..0.72).contains(&r) {
        // Cuatro aspas curvadas
        let vuelta = std::f32::consts::FRAC_PI_2;
        let a = (y.atan2(x) - r * 1.3).rem_euclid(vuelta) / vuelta;
        blanco |= a < 0.35 + 0.3 * r;
    }
    if blanco {
        [255.0, 255.0, 255.0, 1.0]
    } else {
        let t = (y + 1.0) / 2.0;
        [0.0, 135.0 - 45.0 * t, 230.0 - 48.0 * t, 1.0]
    }
}
