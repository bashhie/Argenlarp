# Instalación, primer arranque y partidas

ArgenLARP V2 usa esta estructura:

```text
ArgenLARP/
├── argenlarp-launcher.exe
├── runtime/
│   ├── argenlarp.exe
│   ├── runtime-manifest.json
│   ├── D3D12/
│   ├── fsr/
│   ├── SDL3.dll
│   ├── shader-replace/
│   └── licenses/
└── docs/
```

`runtime/argenlarp.exe` se compila desde VODKA v0.5.4 más el parche del F10
original de ArgenLARP. Las fuentes, comandos y hashes están en la
[guía de integración](../argenlarp-integration/README.md). Los informes de
entregas antiguas no certifican este runtime.

## Primer arranque

1. Extraé la carpeta completa fuera del juego, datos y cachés anteriores.
2. Instalá Visual C++ x64 y WebView2 desde Microsoft si faltan.
3. Abrí `argenlarp-launcher.exe` y seleccioná tu instalación compatible y la
   carpeta ArgenLARP o `runtime/argenlarp.exe` en Play.
4. Elegí carpetas separadas y externas de datos y caché. Revisá las opciones
   importadas: las extensiones históricas no soportadas se conservan para
   recuperación y deben resolverse antes de iniciar.
5. Revisá Runtimes y el preview del comando; elegí el perfil Series S/X
   adecuado. **Launch ARGENLARP** inicia el runtime y registra PID, padre,
   ruta real de imagen, hashes, logs y salida.

La instalación del juego debe conservar su estructura original. No copies
archivos del juego, partidas o cachés dentro del paquete. Los proveedores DLSS
y Streamline son opcionales; su presencia no demuestra que hayan inicializado.
La disponibilidad depende del hardware y driver. En equipos con dos GPU, usá
la ruta `runtime/argenlarp.exe` en la preferencia gráfica de alto rendimiento
de Windows y comprobá el adaptador real en los logs.

El primer inicio puede compilar shaders y pipelines. Esperá a que el motor
libere la entrada; si aparece la pantalla de espera, Enter/Start permite
continuar. F10 abre el menú original de ArgenLARP sobre los ajustes nativos
de VODKA; F9 alterna el HUD. Home/End cambia de sección y Q/E de página.
Controls conserva el editor nativo; Apply/Cancel gestiona cambios gráficos.

## Datos y configuración

El launcher preserva los `LARP_*` soportados por v0.5.4, el esquema nativo
de `settings.ini` y `bindings.ini`. Resolución se guarda en un sidecar y se
envía con `LARP_RESOLUTION`. No mezcles el viejo `controls.ini` con los bindings
del motor. La edición externa se bloquea mientras el proceso corre; después
del cierre usá Reload para leer los cambios realizados en F10.

```powershell
# Consultá desde el mismo entorno que muestra el preview del launcher:
.\runtime\argenlarp.exe --version
.\runtime\argenlarp.exe config
Get-FileHash -LiteralPath '.\runtime\argenlarp.exe' -Algorithm SHA256
```

El CLI informa `argenlarp 0.5.4+argenlarp.f10`; el manifiesto registra el pin
VODKA, digest del parche y todos los componentes. Mantener el mismo nombre
de archivo no basta para aprobar otro ejecutable.

<a id="partidas"></a>

## Migrar partidas

Cerrá todos los runtimes y respaldá origen y destino. Localizá la carpeta del
título bajo el `dataDir` efectivo y copiá **saves y storage** conservando el
nivel de carpetas. No copies la configuración de otro port al migrar partidas.

```text
<dataDir>/<titleId>/
├── saves/
└── storage/
```

La página Save Games ofrece backups ZIP con validación y previsualización.
Una partida nueva inesperada requiere revisar las rutas antes de sobrescribir
datos. Leé [el formato de backups](v2-save-archives.md).

## Actualizar

Extraé cada versión en una carpeta nueva, conservá la anterior y seleccioná
tus carpetas externas de datos/caché. No borres cachés para aplicar una
actualización de nombre o F10. Los shaders y dependencias deben corresponder
al manifiesto del runtime. La [validación actual](../argenlarp-integration/VALIDATION.md)
separa build, proceso, gameplay y paquete extraído.
