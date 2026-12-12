# Vozbit 0.6.2 — destino nativo del dictado

Al iniciar el dictado, Vozbit recuerda el campo y su selección. Consultar otra aplicación o pestaña conserva ese destino. Elegir otro editor mediante clic o Tab lo actualiza, también durante el procesamiento. Antes del pegado se fija el destino y se comprueba el campo. El texto se pega completo, sin pulsar Enter.

## Cambios

- Referencias nativas al editor y al punto de inserción, en vez de depender únicamente del foco actual.
- Recuperación de pestañas por UI Automation y comprobación de su selección antes de pegar. Sin extensiones, conector de navegador, puertos ni servicios nuevos.
- Espera breve para que el foco de Tab se actualice. Las respuestas antiguas no sustituyen elecciones posteriores.
- Si el campo desaparece, se conserva el dictado. Una entrega sin confirmar muestra ese problema de entrega, sin atribuirlo al reconocimiento.
- Pastilla, colores, modelo Parakeet y procesamiento del audio conservados.

## Verificación

| Comprobación | Resultado |
| --- | --- |
| Pruebas de Rust | 52 aprobadas |
| Pruebas reales de escritorio | 5 aprobadas, 17 escenarios |
| Cambio de aplicación sin elegir otro editor y elección de otro campo | Aprobado |
| Pestaña original, otro chat y selección con Tab | Aprobado |
| Párrafos de 67.216 unidades UTF-16 en textarea y contenteditable | Texto exacto, una entrega y ningún envío del chat |
| Cierre, recarga del destino y cancelación | No se pega en otro campo |
| Comprobaciones estáticas | 36 aprobadas |
| Mutaciones del núcleo de elección | 7 detectadas de 7 seleccionadas |

Las pruebas utilizaron Chrome 159 y editores WinForms en procesos separados, perfiles temporales, extensiones desactivadas y sin forzar la accesibilidad del navegador. La ejecución final pasó sin escritura simultánea del usuario. No se enviaron mensajes ni se incorporaron datos de ensayo al historial personal.

La compatibilidad depende de que el editor exponga accesibilidad y acepte entrada de Windows. Codex, Word y todos los editores de terceros no se han validado individualmente en esta ejecución; no se garantiza compatibilidad universal. Un editor elevado o un control inaccesible puede requerir copia manual. En campos modernos, Windows puede necesitar activar brevemente la ventana de destino.

## Entrega

Ejecutable: `app/src-tauri/target/release/voicetext-local.exe`.

Instalador: `app/src-tauri/target/release/bundle/nsis/Vozbit_0.6.2_x64-setup.exe`, 1.081.900.889 bytes. CRC32 NSIS `88ac9929` y los 32 archivos aprobados por 7-Zip. Payload Windows x64 comprobado; sin extensiones ni bases de datos personales. Huellas en `SHA256SUMS-v0.6.2.txt`.

Se abrió el ejecutable de distribución 0.6.2 desde esa ruta, con ventana «Vozbit» y respuesta correcta. La app queda abierta con los ajustes existentes. El instalador no se ejecutó y la instalación anterior no se sustituyó.
