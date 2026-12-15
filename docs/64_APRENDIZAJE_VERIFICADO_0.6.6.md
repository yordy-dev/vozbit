# Vozbit 0.6.6: aprendizaje de correcciones

## Problemas encontrados y corregidos

| Problema comprobado | Corrección |
| --- | --- |
| La edición rápida eliminaba el texto que el observador buscaba al arrancar. | Se conserva antes del pegado la identidad exacta del campo, el documento esperado y el fragmento insertado. |
| PowerShell rechazaba rutas de Windows con prefijo `\\?\`; fallaba al cargar su archivo auxiliar. | Se verifica el archivo original y se usa su ruta DOS o UNC compatible al ejecutarlo. Se fijaron los finales de línea de ambos scripts para conservar sus firmas al clonar el repositorio. |
| Avisos sucesivos desde hilos temporales podían cerrar la aplicación por una fábrica WinRT invalidada. | Se conserva el apartamento MTA durante la vida del proceso. El volcado local situó el fallo en la creación de `XmlDocument`; cuatro avisos consecutivos superaron la regresión. |
| El seguimiento podía terminar sin explicar el motivo. | Ahora se comunican fallos de inicio, lectura o guardado. Con un destino identificado no se acepta otro campo por compartir posición o identificador visual. |
| Treinta segundos resultaban insuficientes para revisar textos largos. | Observación de hasta dos minutos, cancelada al iniciar otro dictado, desactivar aprendizaje o entrar en modo privado. |

## Comportamiento para usarlo

1. Mantén activado **Aprender al corregir** en Ajustes, fuera del modo privado.
2. Dicta y corrige la palabra directamente en el campo donde se pegó el texto. No necesitas copiarla a Vozbit ni usar un atajo adicional.
3. Deja de escribir aproximadamente un segundo. El aviso **Palabra aprendida** confirma el guardado; Diccionario muestra la forma correcta y permite quitarla con la X.
4. Si un dictado posterior produce la variante equivocada guardada, Vozbit aplica la sustitución antes de entregarlo. Esto guarda vocabulario y alias locales; no reentrena el modelo acústico.

## Verificación realizada

- 63 pruebas unitarias, 36 comprobaciones estáticas, compilación del frontend y 18 pruebas del detector de correcciones aprobadas.
- Prueba integrada con pegado real en un editor de Windows, `textarea` y `contenteditable` de Chrome, sin extensiones. Incluye un campo de **51.907 unidades UTF-16**, edición anterior al arranque del observador y corrección después de **32 segundos**.
- En cada editor se verificaron SQLite, evento de actualización, lista del diccionario, notificación recibida por Windows y aplicación de las correcciones al volver a procesar el texto. Ejemplos: `girosol → girasoles`, `postgre → PostgreSQL`, `Rook → RUC` y tildes.
- También se comprobó que editar otro campo no aprende palabras y que aprendizaje desactivado y modo privado impiden iniciar la observación.
- Regresión de entrega completa en navegador con texto largo, Tab, recarga, cierre del destino y cancelación: aprobada.
- Dos mutaciones seleccionadas de la función de rutas fueron detectadas por sus pruebas, en una copia aislada del código. Crapper se ejecutó sin cobertura instrumentada; Dryer no encontró duplicados en los módulos revisados.

Las pruebas usaron perfiles y documentos desechables. No se agregaron palabras de prueba a los datos personales.

## Límites

El editor debe exponer su texto mediante accesibilidad de Windows. No se garantiza compatibilidad universal con todas las aplicaciones. Se observan hasta 200.000 unidades UTF-16 y se procesan hasta 20 candidatos por dictado. Se aprenden sustituciones claras de palabras; no se convierten cambios arbitrarios de números, signos o párrafos en reglas globales. Una variante nueva o ambigua puede necesitar otra corrección.

El diseño, los colores, la pastilla, el motor Parakeet y los datos existentes se conservan. El instalador se verifica por separado; el usuario realiza la instalación.

## Paquete entregado

Instalador NSIS comprobado sin ejecutarlo: **1.081.809.278 bytes**, CRC32 `77337b54`, 32 archivos y prueba completa del archivo comprimido aprobada. No incluye bases de datos, historiales ni perfiles de prueba. El ejecutable interno y ambos scripts coinciden con la copia de la aplicación abierta y con los recursos verificados. Las huellas están en `SHA256SUMS-v0.6.6.txt`; la del ejecutable corresponde al archivo instalado, no al binario intermedio de compilación.
