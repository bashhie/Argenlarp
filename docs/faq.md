# Preguntas frecuentes de ArgenLARP

**¿Qué runtime usa?** `runtime/argenlarp.exe`, construido directamente desde
VODKA v0.5.4 y el parche del F10 original de ArgenLARP. El launcher es
`argenlarp-launcher.exe`. El [contrato de integración](../argenlarp-integration/README.md)
registra fuente, pin y comandos reproducibles.

**¿Incluye el juego?** Necesitás tus archivos compatibles. El proyecto no los
distribuye ni los descarga. No incluyas juego, saves o cachés en el paquete.

**¿Cómo verifico el build?** Compará el SHA-256 y
`runtime/runtime-manifest.json`. El CLI `runtime/argenlarp.exe --version`
informa `argenlarp 0.5.4+argenlarp.f10`. El launcher valida el digest del
parche F10 y consulta a Windows la ruta real del proceso hijo.

**¿Qué hacen F9 y F10?** F9 conserva el HUD de VODKA. F10 abre el menú
original de ArgenLARP con el input y los setters de VODKA. Home/End cambia
de sección, Q/E de página, Enter selecciona y Escape vuelve. Graphics usa
Apply/Cancel; las opciones respetan aplicación inmediata, reset o reinicio.

**¿Sirve mi configuración anterior?** Se preservan los ajustes nativos de
VODKA y los `LARP_*` admitidos en ese pin. El campo `paths.larpExe` conserva
su nombre, pero selecciona `argenlarp.exe`. Los controles nativos usan
`bindings.ini`. Las extensiones antiguas no compatibles permanecen
recuperables y bloquean el inicio hasta que se resuelvan.

**¿Dónde están mis partidas?** En el `dataDir` que muestra el launcher.
Consultá [migración y carpetas](setup-and-quickstart.md#partidas). Mantené
datos y caché separados del juego, del código y del paquete. No se borran
automáticamente al actualizar.

**¿Están probados gameplay y rendimiento?** Consultá la
[validación actual](../argenlarp-integration/VALIDATION.md) para la pareja
exacta de hashes. Una build, un proceso activo o un swap chain no certifican
gameplay ni una mejora de FPS. AMD/Linux y otras máquinas requieren pruebas
propias.
