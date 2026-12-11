# Vozbit 0.6.1

- Inicio y Diccionario simplificados; selector de micrófono propio y Ajustes organizados.
- Temas Sistema, Claro y Oscuro, con acento sólido o degradado. Se conserva la pastilla flotante aprobada.
- Parakeet Ultra Q8 residente y reconocimiento anticipado durante la grabación. Mismos pesos y decodificador, sin transcripción remota.
- Entrega del texto completo mediante un solo pegado, con comprobación de contenido en editores compatibles y respeto del ajuste de portapapeles.
- Cancelación del trabajador y recuperación con el audio completo si una unión de fragmentos no resulta segura.

## Verificación

- 46 pruebas de Rust, 36 comprobaciones estáticas y compilación de distribución aprobadas.
- Tres audios sintéticos largos conservaron las mismas palabras y números del reconocimiento completo. En la muestra de 111,53 segundos, la espera de reconocimiento al finalizar pasó de 46,35 a 4,27 segundos; el formato y el pegado son etapas adicionales.
- Texto de 52.516 unidades UTF-16 pegado íntegramente y comprobado en un editor de Windows, un cuadro de texto de Chrome y un chat local `contenteditable`.
- Instalador comprobado mediante CRC32 NSIS y prueba completa de sus archivos con 7-Zip.

## Actualizar

Descarga y ejecuta `Vozbit_0.6.1_x64-setup.exe`. El instalador incluye los motores y modelos locales. Los ajustes y datos locales existentes se conservan.

Comprueba la huella del instalador con `SHA256SUMS-v0.6.1.txt`. No está firmado digitalmente: Windows puede mostrar una advertencia de editor desconocido.

El reconocimiento puede cometer errores y el tiempo depende del equipo. La recuperación automática de un campo situado en otra pestaña requiere trabajo adicional y no se presenta como resuelta en esta versión. Consulta el informe adjunto para los resultados y límites de las pruebas.
