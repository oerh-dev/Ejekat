# Ejekat

Control de ventiladores para la **HP Pavilion Gaming 15-dk1xxx**, hecho en Rust con [Slint](https://slint.dev). *Ejekat* significa «viento» en náhuat.

La BIOS de esta laptop limita los ventiladores al nivel 42 aunque el procesador esté a 97 °C. Ejekat los sube hasta 53 cuando la CPU o la GPU lo necesitan.

![Ventana de Ejekat con datos de ejemplo](capturas/ejekat.png)

## Laptops compatibles

> [!WARNING]
> Ejekat escribe en el controlador interno (EC) de la laptop, y cada modelo usa registros distintos. Por eso el programa y el instalador se niegan a funcionar en otra placa. No quites esa comprobación: un valor en el registro equivocado puede causar fallos.

| Modelo | Placa | Estado |
|---|---|---|
| HP Pavilion Gaming 15-dk1xxx (Intel de 10.ª generación) | **8741** | ✅ Compatible |
| HP Pavilion Gaming 15-dk0xxx | Otra | ❌ No compatible. La configuración pública de NBFC para ese modelo usa otro registro |
| HP Pavilion Gaming 15-ec, Omen, Victus y demás HP | Otra | ❌ No compatible |
| Otras marcas | Otra | ❌ No compatible |

Se ha probado en **un solo equipo**: 15-dk1xxx con Intel Core i7-10750H, NVIDIA GTX 1660 Ti Max-Q, BIOS F.50 y Windows 11. Otras variantes con la placa 8741 deberían funcionar, pero no están comprobadas.

Para saber qué placa tienes, ejecuta esto en PowerShell. Debe responder `8741`:

```powershell
(Get-CimInstance Win32_BaseBoard).Product
```

## Perfiles

| Perfil | Refuerza desde | Nivel |
|---|---|---|
| Automático | Nunca: decide la BIOS | Hasta 42 |
| Equilibrado | 80 °C en CPU o 70 °C en GPU | 46, 50 o 53 |
| Rendimiento | 65 °C en CPU o 58 °C en GPU | 46, 50 o 53 |
| Máximo | Siempre | 53 |
| Personalizado | Las temperaturas que elijas | De 42 a 53 |

- Manda la temperatura que más ventilación pida. Los ventiladores comparten un solo control, así que no se ajustan por separado.
- Sube al instante y baja cuando el equipo lleva 20 segundos más frío.
- La X esconde la ventana en la bandeja. Con clic derecho en el icono se cambia de perfil o se sale.
- Puede iniciar con Windows, escondido y con el último perfil.

El 100 % que muestra la ventana es el nivel 53, el más alto probado, no el máximo físico del ventilador. Si la laptop se frena por calor incluso al máximo, probablemente necesite limpieza y pasta térmica nueva.

## Seguridad

- Solo escribe en dos registros del EC: 15 (modo) y 20 (velocidad).
- Nunca fija menos de 42, el máximo de la BIOS, ni más de 53.
- Al salir, o si falla, devuelve el control a la BIOS.
- Si se termina a la fuerza, los ventiladores se quedan en el refuerzo hasta abrirlo de nuevo.

## Requisitos

**Para usarlo:** Windows 11 de 64 bits, una laptop compatible y permiso de administrador. El instalador incluye PawnIO. La temperatura de la GPU necesita el controlador de NVIDIA.

**Para compilarlo:**

| Herramienta | Para qué |
|---|---|
| [Rust](https://rustup.rs) estable, `x86_64-pc-windows-msvc` | Compilar el programa (probado con 1.101) |
| [Visual Studio Build Tools](https://visualstudio.microsoft.com/es/downloads/) con «Desarrollo para el escritorio con C++» | Enlazador y SDK de Windows 11 |
| [Inno Setup 7](https://jrsoftware.org/isinfo.php) | Crear el instalador |

### Dependencias de Rust
Cargo las descarga solo al compilar. `Cargo.lock` fija la versión exacta de todas, incluidas las indirectas.

| Crate | Versión | Licencia | Para qué |
|---|---|---|---|
| [`slint`](https://crates.io/crates/slint) | 1.19 | GPL-3.0, gratuita con atribución o comercial | Interfaz y bandeja |
| [`libloading`](https://crates.io/crates/libloading) | 0.8 | ISC | Cargar PawnIO y NVML |
| [`slint-build`](https://crates.io/crates/slint-build) | 1.19 | Como `slint` | Compilar la interfaz (solo al compilar) |
| [`winresource`](https://crates.io/crates/winresource) | 0.1 | MIT | Icono y datos del ejecutable (solo al compilar) |

### Componentes incluidos

| Archivo | Versión | Licencia | Para qué |
|---|---|---|---|
| `instalador/PawnIO_setup.exe` | [PawnIO 2.2.0](https://github.com/namazso/PawnIO.Setup/releases/tag/2.2.0) | GPL-2.0 o posterior, con excepción ([código](https://github.com/namazso/PawnIO)) | Controlador firmado para acceder al hardware |
| `modulos/LpcACPIEC.bin` | [PawnIO.Modules 0.2.12](https://github.com/namazso/PawnIO.Modules/releases/tag/0.2.12) | LGPL-2.1 o posterior | Hablar con el EC |
| `modulos/IntelMSR.bin` | PawnIO.Modules 0.2.12 | LGPL-2.1 o posterior | Temperatura de la CPU |

Son los archivos originales, sin modificar. Al desinstalar Ejekat, PawnIO no se quita porque otros programas pueden usarlo.

## Compilar

```powershell
git clone https://github.com/oerh-dev/Ejekat.git
cd Ejekat
powershell -ExecutionPolicy Bypass -File .\compilar.ps1
```

El script ejecuta las pruebas, compila y deja el instalador en `instalador\salida`.

## Créditos

- [PawnIO](https://pawnio.eu), de namazso.
- [NBFC-Linux](https://github.com/nbfc-linux/nbfc-linux), cuya configuración «HP Pavilion dk15» confirmó los registros de esta laptop.
- Interfaz hecha con [Slint](https://slint.dev).

Proyecto independiente, sin relación con HP. Úsalo bajo tu responsabilidad.
