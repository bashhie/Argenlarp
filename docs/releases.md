# Publicaciones, paquetes y caché

El producto usa **`argenlarp-launcher.exe` → `runtime/argenlarp.exe`**. El
runtime se construye directamente desde VODKA v0.5.4
(`901ec6ca149c3440dbd732abfc98f64d00438ffe`) y el parche autorizado del F10
original y la identidad de ArgenLARP. El clon oficial permanece limpio.

`runtime/runtime-manifest.json` identifica versión, pin, build ID, digest del
parche, SHA-256 y dependencias. `--version` informa
`argenlarp 0.5.4+argenlarp.f10`. Los nombres de versiones de los proyectos
upstream no identifican una release de ArgenLARP.

## Entrega

`ARGENLARP-SOURCE.zip` incluye las fuentes correspondientes, el pin y el
parche reproducible. `ARGENLARP-RELEASE.zip` incluye el launcher y la carpeta
`runtime/`, con dependencias permitidas, shaders y licencias.
`ARGENLARP-SHA256SUMS.txt` identifica ambos archivos. Conservá los ZIP juntos.

Los tres entry points `tools/vodka-native.py package`,
`tools/package-release.py` y `tools/package-v2.py` usan el mismo gate de
gameplay para la pareja exacta de hashes. El paquete no se entrega como
verificado hasta probar también la extracción limpia en gameplay. Ver
[comandos](../argenlarp-integration/README.md#validation-and-packaging) y
[estado actual](../argenlarp-integration/VALIDATION.md).

## Actualizar y verificar

Extraé cada versión completa a una carpeta nueva y conservá los datos y cachés
externos. No mezcles shaders o DLL de distintos manifiestos. Los proveedores
opcionales se obtienen de sus editores mediante Runtimes cuando corresponda.

```powershell
Get-FileHash -LiteralPath '.\ARGENLARP-RELEASE.zip' -Algorithm SHA256
Get-FileHash -LiteralPath '.\ArgenLARP\runtime\argenlarp.exe' -Algorithm SHA256
.\ArgenLARP\runtime\argenlarp.exe --version
```

La identidad y el F10 no cambian los shaders, claves de caché o composición
GPU del pin: **Cache: NONE** respecto de VODKA v0.5.4. No se ha medido una
mejora de FPS por este cambio. La validación local no implica cobertura de
AMD, Linux/Proton ni otras máquinas; cada informe debe indicar su hardware,
driver, perfil y estado de caché.
