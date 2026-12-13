# Vozbit 0.6.5 — destino y notificaciones

| Hueco encontrado | Corrección |
| --- | --- |
| El destino se observaba solo desde el inicio del dictado. | Un único observador nativo recuerda el último campo elegido mientras Vozbit está abierto, incluso antes de grabar. No registra las teclas escritas. |
| Clic al regresar al chat todavía pendiente de procesar. | Espera breve al clic o Tab y actualización del punto de inserción, también dentro del mismo campo. |
| Cambio de campo mientras se prepara el pegado. | Vuelve a comprobar la intención y el foco; puede renovar el destino antes del primer pegado. Nunca repite un envío que podría haberse procesado. |
| Un texto repetido podía parecer una confirmación nueva. | Compara el contenido completo esperado tras la inserción, incluidos el texto anterior y posterior y la selección. |
| Un chat vacío exponía su nombre «Mensaje» como texto accesible. | El valor vacío real tiene prioridad sobre ese nombre al confirmar la inserción. |
| Un editor lento podía leer el portapapeles después de restaurarlo. | Ante un resultado incierto se conserva el dictado en el portapapeles y en Inicio, sin Enter automático; se indica que hay que comprobar el destino. |
| Otra operación podía reiniciar la cancelación de un dictado todavía activo. | Exclusión de grabación, procesamiento y reprocesamiento hasta terminar la operación anterior. |
| Elegir una contraseña o un editor propio podía conservar el chat externo anterior. | Esa elección invalida el destino anterior; no se envía el dictado a otro campo como sustituto. |
| Notificación atribuida a PowerShell al ejecutar desde `target/release`. | Notificación WinRT con identidad `com.voicetext.local` e icono propio de Vozbit, tanto instalada como ejecutada desde la compilación. Eliminado el proveedor que aplicaba esa identidad predeterminada. |

## Comprobaciones

Pruebas locales aisladas de retorno entre aplicaciones, elección tardía de otro campo, movimiento del cursor dentro del mismo campo, términos repetidos y párrafos largos en textarea y contenteditable. También Enter activado/desactivado, entrega única, cancelación, cierre y recarga del destino. Windows aceptó una notificación con identidad de Vozbit y el icono integrado; la notificación de prueba se retiró de su historial.

62 pruebas de Rust y 36 comprobaciones estáticas aprobadas. La pasada final confirmó contraseña bloqueada (2,27 s), retorno y elección tardía del destino (21,64 s) y Enter con sus protecciones (47,22 s). La prueba de texto largo, cierre y recarga también pasó (19,86 s). Las tres mutaciones seleccionadas de los límites de inserción fueron detectadas por las pruebas; no se midió cobertura instrumentada. No se modificaron el modelo Parakeet, la pastilla ni los colores aprobados. No se enviaron mensajes de prueba a servicios reales ni se añadió texto al historial personal.

## Límites

Windows puede impedir el acceso a aplicaciones elevadas, campos de contraseña o editores sin accesibilidad suficiente. Un campo destruido o una conversación recargada no se sustituye por otro elegido por conjetura. Si no se puede confirmar el destino, Vozbit conserva el resultado para recuperarlo. Los fallos de envío parcial y los bloqueos del sistema tienen tratamiento conservador; no se afirma haber provocado todos esos fallos del sistema en las pruebas.

Las notificaciones antiguas atribuidas a PowerShell no se eliminan ni se reescriben; las nuevas usan Vozbit.

Detalles del proveedor anterior: [identidad de notificaciones en Tauri](https://github.com/tauri-apps/plugins-workspace/blob/v2/plugins/notification/src/desktop.rs). Referencia de Windows: [identidad de aplicaciones de escritorio](https://learn.microsoft.com/en-us/windows/win32/shell/appids).

## Entrega

Instalador Windows x64 verificado: 1.081.963.820 bytes, CRC32 `5ba27a6b` y descompresión correcta de sus 32 archivos, sin bases personales ni extensiones. La app compilada permite activar, desactivar y conservar el ajuste de Enter; la comprobación utilizó un perfil aislado.

La 0.6.5 quedó abierta con los ajustes habituales, sin el puerto temporal de depuración. Su ejecutable coincide con el incluido en el instalador. `SHA256SUMS-v0.6.5.txt` contiene las huellas del instalador y de su ejecutable interno; el binario sin empaquetar de Tauri tiene un marcador interno diferente. No se ejecutó el instalador ni se borraron datos personales.

Actualización: [Vozbit 0.6.5](https://github.com/yordy-dev/vozbit/releases/tag/v0.6.5).
