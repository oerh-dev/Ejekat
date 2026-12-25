# Prueba y compila Ejekat, y crea su instalador en instalador\salida
# Requisitos: Rust (MSVC) e Inno Setup 7
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

# Rust guarda en el ejecutable las rutas del codigo. Se cambian por nombres neutros para no
# publicar el usuario de Windows. Si coinciden varias, manda la ultima.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rutas = [ordered]@{ $env:USERPROFILE = 'usuario'; $cargoHome = 'cargo'; $PSScriptRoot = 'ejekat' }
# Esta variable sustituye a .cargo\config.toml, por eso se repite crt-static.
$opciones = @('-C', 'target-feature=+crt-static') + @(foreach ($r in $rutas.Keys) {
    "--remap-path-prefix=$r=$($rutas[$r])"
    "--remap-path-prefix=$($r.Replace('\', '/'))=$($rutas[$r])"
})
$antes = $env:CARGO_ENCODED_RUSTFLAGS
$env:CARGO_ENCODED_RUSTFLAGS = $opciones -join [char]0x1f
try {
    cargo test --release --locked
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    cargo build --release --locked
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
} finally { $env:CARGO_ENCODED_RUSTFLAGS = $antes }

# Comprueba que no quede ninguna.
$bytes = [IO.File]::ReadAllBytes("$PSScriptRoot\target\release\ejekat.exe")
foreach ($cod in [Text.Encoding]::ASCII, [Text.Encoding]::Unicode) {
    if ($cod.GetString($bytes) -match "[\\/]Users[\\/]+$([regex]::Escape($env:USERNAME))\b") { throw 'El ejecutable todavia contiene rutas de tu usuario' }
}
$iscc = "$env:ProgramFiles\Inno Setup 7\ISCC.exe"
if (-not (Test-Path $iscc)) { throw "No encuentro Inno Setup 7 en $iscc" }
& $iscc /Q instalador\setup.iss
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Get-ChildItem instalador\salida\*.exe | Select-Object Name, Length
