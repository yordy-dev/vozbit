# Vozbit 0.6.3 — procesamiento y Enter opcional

Parakeet mantiene sus pesos, decodificador y trabajador residente. El reconocimiento empieza antes durante la grabación, conserva tres segundos de contexto y confirma el solapamiento antes de añadir palabras. El texto ya confirmado no se reescribe por una interpretación distinta del siguiente fragmento.

Al terminar la captura se recoge toda la cola pendiente y se evita decodificar ventanas intermedias innecesarias. El último resultado solo se reutiliza cuando ya cubre exactamente todas las muestras capturadas. Se conserva la recuperación con audio completo ante una inconsistencia.

## Espera medida después de hablar

Audios de prueba alimentados al ritmo real, en este equipo, con el mismo modelo y dos hilos:

| Audio | Versión anterior | Planificación nueva |
| --- | ---: | ---: |
| Párrafo de 34,66 s | 3,270 s | 1,375 s |
| Explicación continua de 34,83 s | 9,231 s | 1,461 s |
| Párrafo largo de 111,53 s | 4,159 s | 1,879 s |

El error léxico normalizado frente a las referencias fue 0, 5 y 8 palabras tanto en el reconocimiento completo como en el anticipado nuevo. No aumentó en estas muestras. La medición termina al obtener el texto interno: formato, diccionario y entrega añaden su propio tiempo. La carga del equipo y una recuperación completa pueden aumentar la espera; no es una garantía universal de latencia ni de transcripción sin errores.

## Enviar con Enter

En **Configuración → Texto y diccionario**, debajo de «Transcripción a portapapeles». Está apagado por defecto y se guarda entre sesiones.

Al activarlo, Vozbit pulsa Enter una sola vez después de comprobar el pegado completo y el campo de destino. No lo pulsa si el pegado no se confirmó, se canceló, cambió la elección del campo o hay modificadores pulsados. Conserva la posición posterior al pegado. En chats y búsquedas suele enviar; en documentos puede crear una línea nueva.

## Verificación

- 57 pruebas de Rust y 36 comprobaciones estáticas aprobadas; frontend compilado.
- Tres pruebas de audio real del motor y comprobación exacta del recuento de muestras.
- Enter comprobado en chats locales con textarea y contenteditable: encendido, apagado y repetición sin doble envío. Cancelación, foco cambiado y falta de confirmación bloquean Enter.
- Enter en un editor nativo conserva el punto posterior al texto. La entrega entre aplicaciones también pasó.
- Cuatro mutaciones seleccionadas del núcleo de planificación y unión fueron detectadas por las pruebas. Las funciones nuevas evaluadas tienen complejidad ciclomática máxima 9; no se midió cobertura instrumentada.

Las pruebas no enviaron mensajes a servicios reales ni añadieron textos de ensayo al historial personal. La compatibilidad depende de la accesibilidad y del comportamiento de cada editor.

## Entrega

Ejecutable e instalador 0.6.3 en preparación. Pendiente la comprobación final del paquete, del interruptor en la app compilada y la apertura normal para probar.
