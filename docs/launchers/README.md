# Plantillas de launcher para Windows

[ArgenLARP](../../README.md) · [Instalación](../setup-and-quickstart.md) · [Controles](../controls-and-input.md)

Las plantillas `.bat` de esta carpeta se copian a la raíz de una instalación
ArgenLARP con `runtime/argenlarp.exe`. Son ejemplos para ejecución directa;
el flujo principal es `argenlarp-launcher.exe`, que verifica la identidad.
No reemplazan las DLL ni compilan el proyecto.

Sus rutas de ejecución usan `runtime/argenlarp.exe` y los bindings nativos
de VODKA. El nombre de la ventana no identifica por sí solo la procedencia.

## Preparación

1. Copiá las plantillas que necesites a una carpeta runtime de prueba.
2. Ejecutá [1-Select-Game-Folder.bat](1-Select-Game-Folder.bat) y elegí la carpeta del juego.
3. Revisá PC Setup y Diagnostics. El helper histórico de NVIDIA sólo informa
   que VODKA no expone el antiguo comando `nv-profile`; no modifica el driver.
4. Elegí el launcher de perfil y dispositivo correspondiente.

`game-dir.txt` contiene la ruta en la primera línea. Si lo creás a mano, guardalo como UTF-8 sin BOM. Los scripts generan logs con timestamp en `logs\`; revisá sus variables antes de usarlos con otra instalación.

| Plantilla | Entrada y prompts |
| --- | --- |
| [3-Play-SeriesS-KBM.bat](3-Play-SeriesS-KBM.bat) / [3-Play-SeriesX-KBM.bat](3-Play-SeriesX-KBM.bat) | `mnk`, prompts `keys`, cámara directa, conducción por teclado |
| [4-Play-SeriesS-Gamepad-Xbox.bat](4-Play-SeriesS-Gamepad-Xbox.bat) / [4-Play-SeriesX-Gamepad-Xbox.bat](4-Play-SeriesX-Gamepad-Xbox.bat) | `pad`, prompts `xbox` |
| [5-Play-SeriesS-Gamepad-PS.bat](5-Play-SeriesS-Gamepad-PS.bat) / [5-Play-SeriesX-Gamepad-PS.bat](5-Play-SeriesX-Gamepad-PS.bat) | `pad`, prompts `playstation`, hooks de gatillos para hardware compatible |

Los efectos PlayStation dependen del backend HID/SDL, el mando y el build. Elegir la plantilla PS no agrega gatillos a un mando que no los tiene.

## Personalizaciones

Agregá las variables antes de invocar el ejecutable y comprobá en el log que llegaron al proceso. Para rutas, usá `%LARP_ROOT%` en las plantillas o la variable del script correspondiente.

Usá sólo opciones admitidas por el pin del motor. Los overrides de unlockers,
telemetría CSV y grabación diferida del runtime anterior no forman parte de
este producto. Consultá el [contrato actual](../../argenlarp-integration/README.md).

La plantilla [2b-Optional-Defender-Exclusion-RunAsAdmin.bat](2b-Optional-Defender-Exclusion-RunAsAdmin.bat) es opcional y modifica una exclusión del sistema. No es un requisito ni una solución universal a fallos; su efecto debe medirse en el sistema concreto.
