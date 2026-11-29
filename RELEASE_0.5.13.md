# Vozbit 0.5.13

## Cambios aprobados

- Inicio simplificado: se retiraron el bloque «Último dictado» y las acciones manuales. Solo aparece una tarjeta temporal si hace falta recuperar texto.
- Historial pulido: el menú nativo se sustituyó por un menú de acciones accesible y coherente con la interfaz.
- Diccionario unificado: formulario claro, palabras manuales/aprendidas/pendientes en una sola lista y retiros confirmados con Guardar o Cancelar.
- Controles visuales coherentes: flechas, restauración, desplegables, diagnóstico y tutorial usan iconos SVG y estados de foco uniformes.
- Aprendizaje local reforzado: espera de accesibilidad para Chromium/Electron, tolerancia a cambios del árbol UIA y verificación de persistencia antes de notificar.

## Verificación

- `npm test`: aprobado; incluye compilación, comprobaciones estáticas, 18 casos de diferencias y seis correcciones observadas en un párrafo largo.
- Rust: 36 pruebas internas y 14 pruebas del formateador aprobadas.
- Auditoría nativa: cuatro temas y todas las pantallas sin desbordamiento horizontal ni controles menores de 36 px.
- Instalador NSIS x64: 1,080,447,498 bytes; SHA-256 `0768557F2E0FFCE5167A5BCCB4B5FFD45F9B0957C9A1432C491CD127B622B610`.

El instalador no está firmado digitalmente; Windows puede mostrar SmartScreen.
