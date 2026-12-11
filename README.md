<p align="center"><img src="docs/argenlarp-logo.png" alt="ArgenLARP" width="260"></p>

# ArgenLARP V2 — 2.0.0-rc.1

ArgenLARP reúne su launcher de escritorio y su menú F10 original con el motor
de **VODKA v0.5.4**, commit **`901ec6ca149c3440dbd732abfc98f64d00438ffe`**.
El runtime se compila directamente como **`runtime/argenlarp.exe`** y el launcher
conserva el nombre **`argenlarp-launcher.exe`**.

```text
argenlarp-launcher.exe
└── runtime/argenlarp.exe
```

El checkout oficial `upstream/vodka` permanece limpio. La compilación usa una
copia independiente del pin más el [parche autorizado de F10 e identidad](argenlarp-integration/f10-integration/argenlarp-runtime.patch).
Se conservan la implementación del motor, las mejoras de rendimiento v0.5.4,
dependencias, esquema de configuración y procedencia de VODKA. El código del
runtime anterior en la raíz se conserva como historia de desarrollo; no se usa
como motor de este producto.

Necesitás tus propios archivos del juego compatible. No se distribuyen archivos
del juego, partidas, cachés ni SDK propietarios. El código de VODKA y ArgenLARP
conserva su atribución y licencia [GPL-3.0-or-later](LICENSE).

## Empezar

Extraé la carpeta completa y abrí `argenlarp-launcher.exe`. En Play, seleccioná
tu juego y la instalación que contiene `runtime/argenlarp.exe` con su
`runtime-manifest.json`. Elegí carpetas externas de datos y caché. El launcher
verifica pin, hashes, dependencias, integración F10 y ruta real del proceso hijo.

F10 abre el menú original de ArgenLARP sobre los ajustes e input nativos de
VODKA; F9 conserva el HUD del motor. Los cambios gráficos respetan las reglas
de aplicación inmediata, reset o reinicio del motor. `settings.ini`,
`bindings.ini` y los `LARP_*` admitidos por v0.5.4 siguen siendo compatibles.
El campo de preferencias `paths.larpExe` conserva su nombre para importar
configuraciones; debe seleccionar `argenlarp.exe`.

## Compilar y verificar

La [guía de integración](argenlarp-integration/README.md) contiene los comandos
reproducibles para preparar el pin, aplicar el parche, compilar con fat LTO,
preparar dependencias y construir el launcher contra el runtime exacto.

- [Compilación](docs/building.md)
- [Instalación](docs/setup-and-quickstart.md)
- [Launcher](launcher/README.md)
- [Detalles del F10](argenlarp-integration/f10-integration/README.md)
- [Notas de entrega](RELEASE_NOTES.md) y [validación del reintento](docs/release-retry-validation-20261211.md)
- [Compilar el ZIP de fuentes](BUILD_FROM_SOURCE.md)
- [Procedencia](docs/upstream-provenance.md) y [avisos de terceros](THIRD_PARTY_NOTICES.md)

La aceptación requiere gameplay real con el launcher y el F10 integrado, ruta
de imagen `argenlarp.exe`, movimiento/cámara, persistencia, cierre y relanzamiento.
Compilar, crear el proceso o inicializar D3D12 no certifica gameplay. Los ZIP
finales usan las verificaciones de `tools/vodka-native.py`; un candidato sin
gameplay certificado se entrega con estado explícito `BLOCKED`. Los informes
de builds antiguos no validan esta pareja de runtime y launcher.
