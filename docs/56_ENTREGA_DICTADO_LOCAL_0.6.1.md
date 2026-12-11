# Vozbit 0.6.1 — dictado local y entrega completa

11 de diciembre de 2026.

## Cambios

- Parakeet Ultra Q8 permanece cargado y reconoce audio durante la grabación. Se conservan los pesos y el decodificador. No se añadieron servicios de transcripción remotos.
- Las ventanas comparten contexto y se unen mediante palabras y tiempos. Se comprueba el recuento completo de muestras. Una unión dudosa o un intervalo omitido provoca recuperación con el audio completo, en vez de entregar un párrafo incompleto.
- Se entrega el texto terminado con una sola operación de pegado, sin simular miles de caracteres. Los campos nativos de Windows tienen entrega síncrona; los navegadores reciben un único atajo de pegado.
- Se respeta «Transcripción a portapapeles». Cuando está desactivada, se restaura el contenido anterior solo si el portapapeles sigue siendo el de Vozbit. Se corrigieron la detección de cambios automáticos de formato y la lectura de comprobación de editores web.
- La cancelación detiene el trabajador e impide entregar resultados cancelados. La pastilla y el diseño aprobado se conservaron.

## Mediciones del reconocimiento

Audios sintéticos en español alimentados al ritmo de una grabación real, en este equipo. Comparación con el reconocimiento completo del mismo modelo y trabajador:

| Audio | Espera al reconocer todo al terminar | Espera con reconocimiento anticipado |
| --- | ---: | ---: |
| Párrafo, 34,66 s | 15,50 s | 3,36 s |
| Explicación continua, 34,83 s | 12,44 s | 2,42 s |
| Párrafo largo, 111,53 s | 46,35 s | 4,27 s |

Las tres muestras conservaron la secuencia de palabras y números del reconocimiento completo, sin aumentar las diferencias léxicas frente a las referencias. Estas mediciones terminan al obtener el texto interno; el formato final y el pegado son etapas adicionales.

## Pegado comprobado

Se verificó el contenido completo, incluido un marcador final, símbolos matemáticos, un emoji y saltos de línea: **52.516 unidades UTF-16**. Se comparó con el texto real del destino y se comprobó la conservación del texto anterior del portapapeles.

| Destino de prueba | Resultado | Tiempo de entrega observado |
| --- | --- | ---: |
| Editor nativo de Windows | Completo y verificado | 270 ms |
| Cuadro de texto en Chrome | Completo y verificado | 358 ms |
| Chat local en Chrome con `contenteditable` | Completo y verificado | 220 ms |

No se enviaron mensajes. Los navegadores utilizaron perfiles aislados y páginas locales. No se utilizaron grabaciones personales ni se añadieron transcripciones de ensayo a tu historial.

## Verificación y límites

Pasaron 46 pruebas de Rust, las pruebas explícitas de audio largo y entrega en los editores anteriores, la compilación del frontend y 36 comprobaciones estáticas. Las pruebas detectaron siete mutaciones seleccionadas de la validación de frecuencia de audio. La revisión de duplicación no encontró candidatos en los tres módulos nuevos evaluados.

El trabajador consumió aproximadamente 1,1 GiB durante las pruebas. El procesamiento anticipado hace más trabajo total por los contextos compartidos, pero reduce la espera después de hablar. Una CPU saturada todavía puede aumentar la demora; se utiliza prioridad por encima de normal con un número acotado de hilos, sin prioridad alta ni de tiempo real.

El reconocimiento sigue siendo estadístico: la puntuación puede variar entre ventanas y no se garantiza ausencia de errores en cualquier grabación o editor. Las mediciones son ensayos concretos, no percentiles ni una garantía universal de latencia.

## Entrega

Ejecutable: `app/src-tauri/target/release/voicetext-local.exe`.

Instalador: `app/src-tauri/target/release/bundle/nsis/Vozbit_0.6.1_x64-setup.exe`.

Compilación de distribución terminada correctamente. El instalador de 1.081.941.709 bytes pasó la comprobación completa de CRC32 NSIS (`cea91717`) y la prueba de sus 32 archivos con 7-Zip. Incluye el trabajador nuevo y los modelos locales. Las huellas están en `SHA256SUMS-v0.6.1.txt`.

Se abrió el ejecutable de distribución **0.6.1**, se comprobó que la ventana «Vozbit» respondía y que su trabajador Parakeet se inició desde los recursos de esa misma compilación. La aplicación queda abierta para probar con tus ajustes actuales. No se ejecutó el instalador ni se sustituyó la instalación anterior.
