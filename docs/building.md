# Compilar ArgenLARP

El build del producto usa **VODKA v0.5.4 + el parche del F10 original**, en una
copia independiente. Cargo genera `argenlarp.exe` directamente; el paquete lo
ubica en `runtime/argenlarp.exe`, junto a sus dependencias y shaders del mismo pin.
El launcher es `argenlarp-launcher.exe`.

Necesitás Rust 1.98.1 MSVC, C++ Build Tools/Windows SDK, DXC, Python, Node,
pnpm y WebView2. Seguí los comandos completos de la
[guía reproducible](../argenlarp-integration/README.md#reproduce-and-stage).
Para compilar el snapshot incluido en el ZIP sin historial Git, usá
[BUILD_FROM_SOURCE.md](../BUILD_FROM_SOURCE.md).

```powershell
python tools/prepare-vodka-f10.py D:/ArgenLARP-builds/derived
python tools/vodka-native.py verify-derived --worktree D:/ArgenLARP-builds/derived
./tools/build-argenlarp-runtime.ps1 -Worktree D:/ArgenLARP-builds/derived -TargetDir D:/ArgenLARP-builds/runtime-target
python tools/vodka-native.py stage-runtime --worktree D:/ArgenLARP-builds/derived --payload D:/ArgenLARP-builds/runtime-target/x86_64-pc-windows-msvc/release --dependencies D:/ArgenLARP-dependencies --output D:/ArgenLARP-candidate/runtime
./tools/build-vodka-launcher.ps1 -RuntimeDirectory D:/ArgenLARP-candidate/runtime
```

El target derivado es `--bin argenlarp`, paquete Cargo `larp`. Se usan
`--locked`, target Windows x64, `target-cpu=x86-64-v3`, fat LTO y una unidad de
codegen, con el build ID del pin y el digest del parche embebidos. El CLI
informa `argenlarp 0.5.4+argenlarp.f10`.

## Runtime

Agility 1.620.2, SDL3 3.4.20, FidelityFX 2.4.0 y sus licencias se verifican con
los hashes de `upstream/vodka/scripts/get-runtimes.ps1`. DLSS/Streamline son
opcionales y conservan las condiciones de sus editores. Los reemplazos
compilados salen de `<copia-derivada>/target/shader-replace`; no uses los
reemplazos del workspace histórico de la raíz.

## Verificación

```powershell
pnpm --dir launcher test
pnpm --dir launcher typecheck
cargo test --locked --manifest-path launcher/src-tauri/Cargo.toml
python -m unittest discover -s tools/tests -v
python tools/vodka-native.py verify-runtime --runtime D:/ArgenLARP-candidate/runtime
& D:/ArgenLARP-candidate/runtime/argenlarp.exe --version
git -C upstream/vodka status --porcelain=v1 --untracked-files=all
```

Para comprobar rutas sin ejecutar gameplay, usá `runtime/argenlarp.exe config`
con el entorno que muestra el preview del launcher. Las pruebas del proceso
real están en `launcher/tests/vodka-native.mjs`; las observaciones visuales e
input y sus límites quedan en [VALIDATION.md](../argenlarp-integration/VALIDATION.md).

`tools/package-release.py`, `tools/package-v2.py` y `tools/vodka-native.py package`
verifican el par runtime/launcher antes de generar los ZIP. Un candidato sin
verificación en juego requiere `--allow-unverified-gameplay` y evidencia con
estado `BLOCKED`; esa limitación queda incluida en la entrega.
