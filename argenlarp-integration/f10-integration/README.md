# Tu F10 de ArgenLARP sobre VODKA

El runtime se compila directamente como **`argenlarp.exe`**, derivado de
**VODKA v0.5.4 + F10 ArgenLARP**. El launcher sigue siendo
**`argenlarp-launcher.exe`** y ejecuta **`runtime/argenlarp.exe`**.
El clon oficial `upstream/vodka` continúa sin modificaciones.

Se prepara una copia de compilación independiente del mismo commit:

```powershell
git -C upstream/vodka worktree add --detach <copia-compilacion> 901ec6ca149c3440dbd732abfc98f64d00438ffe
python tools/prepare-vodka-f10.py <copia-compilacion>
```

El parche completo está en `argenlarp-runtime.patch`, con sus hashes en
`port-provenance.json`. Incluye los seis módulos del F10, los cinco módulos
compartidos con los overlays F9/compilación y la conexión en
`crates/larp-hle/src/settings/menu.rs`, el target Cargo `argenlarp` y la identidad
CLI/build. Conecta el mismo propietario nativo de
F10 a `bridge.rs`, sin segundo atajo ni hook global. Se conservan el editor
nativo de controles, sus bindings y los setters de VODKA. El juego sigue
ejecutándose en VODKA; no se compila ni renombra el `larp.exe` de ArgenLARP.

`appearance.rs` conserva el dibujado GDI de tu F10 existente en
`crates/larp-hle/src/settings/look.rs`: conserva geometría, colores, tipografía,
filas, panel de ayuda y dominios. El registro `port-provenance.json` identifica
el origen y sus hashes. La copia del painter está incluida para reproducir el
parche sin depender de cambios posteriores en el runtime histórico. El helper
de traducción ON/OFF se adapta a etiquetas locales porque VODKA no lo expone.
`window.rs` lo presenta en una ventana propiedad del
runtime que no toma foco ni captura mouse, y se oculta al cambiar de aplicación.
Esta variante evita tocar shaders, cachés y la composición GPU de VODKA. No hay
inyección de DLL ni modificación de memoria de otro proceso.

El adaptador mantiene Graphics, Apply/Cancel, presets, seis perfiles, Controls,
Interface y Advanced. Los cambios gráficos se guardan antes de publicarse a los
setters nativos. Se conserva la política de aplicación inmediata, reset o
reinicio definida por VODKA. Resolución sigue en el launcher. Las páginas de
diagnóstico del motor ArgenLARP no tienen proveedores equivalentes en este port;
muestran su limitación y remiten a logs/F9, sin inventar métricas.

Esta es una integración de UI en validación. Compilar el puente no prueba
composición, foco, controles, persistencia ni funcionamiento en gameplay. Las
particularidades de Windows, borderless y frame generation requieren pruebas
reales. No se generan los ZIP finales mientras esas pruebas no pasen.

La validación actual y sus bloqueos se registran en
[`f9-f10-release-validation-20261211.md`](../../docs/f9-f10-release-validation-20261211.md).
El painter conserva un solo hilo y usa espera nativa compatible con mensajes de
Windows; al terminar las animaciones duerme hasta recibir una revisión o un
evento de la ventana del juego. Los snapshots de jobs omiten muestras en carrera
y no fabrican totales. Para ejecutar el test de serialización SM 6.6 con el mismo
SDK del producto, el runner configura `ARGENLARP_TEST_AGILITY` con la carpeta de
Agility 1.620.2; esta variable solo se consulta dentro del test.
