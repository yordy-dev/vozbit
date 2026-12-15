# Dictado local anticipado — ejecución aprobada

Base: `2bd55b58139cb87e6573ce08ca59f92ae4a8b9f2`. El usuario aprobó implementar la propuesta local manteniendo Parakeet, probar párrafos largos y dejar la app abierta. Los cambios previos de interfaz 0.6.0 y `concepts_brief.md` se conservan; no se incluyen como cambios nuevos de este trabajo.

- [x] Trabajador Parakeet residente, protocolo PCM local y compilación reproducible; mismos pesos y decodificador.
- [x] Anticipar ventanas con contexto, verificar muestras completas y reconciliar solapamientos; volver al reconocimiento completo si no se puede unir con seguridad.
- [x] Entrega completa por pegado, respetando destino, cancelación y ajuste de portapapeles.
- [x] Pruebas de límites, cancelación, dictados largos naturales y entrega real en un editor; medir espera tras terminar y comparar con el reconocimiento anterior.
- [x] Compilar ejecutable e instalador, documentar resultados y limitaciones reales y dejar la nueva app abierta.

Publicación autorizada posteriormente por el usuario: subir los cambios aprobados y publicar la actualización 0.6.1 con el instalador comprobado. La propuesta de destino entre pestañas se analiza por separado y todavía no se implementa.

Registro: diagnóstico previo en `docs/55_INVESTIGACION_LATENCIA_VOZBIT.md`; se conserva la ruta antigua como recuperación ante errores. No se modifica la pastilla ni el diseño aprobado.

## Destino automático — implementación autorizada

Base: `d4ee851`. El usuario aprobó recordar el último campo elegido entre aplicaciones y pestañas, y rechazó utilizar una extensión. Implementación exclusivamente nativa de Windows. Sin agentes ni capturas adicionales.

- [x] Pruebas de elección explícita, navegación pasiva, eventos tardíos y entrega única.
- [x] Retener el campo y selección nativos; actualizar solo por interacción con otro editor.
- [x] Recuperar la pestaña mediante accesibilidad nativa; retirar el complemento, conector, registro temporal y opción de ajustes.
- [x] Entrega verificada, cancelación y recuperación cuando el destino desaparece, sin Enter automático.
- [x] Cinco pruebas reales de escritorio aprobadas: 17 escenarios entre aplicaciones, ventanas y pestañas, con recarga y párrafos de 67.216 unidades UTF-16. Chrome 159, extensiones desactivadas y sin forzar accesibilidad.
- [x] Compilar 0.6.2, comprobar CRC32 y los 32 archivos del instalador, documentar compatibilidad y abrir el ejecutable nuevo para probar. Pastilla y colores sin cambios.

## Procesamiento y Enter opcional — implementación autorizada

El usuario aprobó corregir la espera posterior al dictado y añadir un interruptor para pulsar Enter después de pegar. Mantener Parakeet, procesamiento local, destino nativo, pastilla y colores. Enter desactivado por defecto, únicamente tras pegado confirmado y con foco comprobado; no repetir ante resultado incierto.

- [x] Medir la versión anterior con audio de prueba largo y separar reconocimiento de entrega.
- [x] Reducir trabajo pendiente al terminar, conservar todas las muestras y comprobar calidad con el mismo modelo y decodificador.
- [x] Persistir y mostrar «Enviar con Enter» en Texto y diccionario; comprobar encendido, apagado, cancelación, cambio de foco y posición posterior al pegado.
- [x] Verificar las pruebas relevantes, compilar 0.6.3, comprobar el instalador y dejar la app abierta con los ajustes existentes. Integridad y 32 archivos aprobados; interruptor comprobado en la app compilada, valor original restaurado y apertura normal sin depuración temporal.

## Destino y notificaciones 0.6.5 — corrección autorizada

El usuario informa de pegado incorrecto al consultar otra app y volver a seleccionar ChatGPT al terminar. Autoriza investigar, corregir, probar y subir los cambios. Se usa comprobación en este contexto; no se presenta como revisión Goldfish independiente.

- [x] Mantener un observador nativo compartido durante la vida de la app, con elección explícita y sin capturar teclas escritas; separar el destino de entrega del seguimiento posterior.
- [x] Esperar al clic/Tab pendiente y refrescar el punto de inserción antes de congelar la entrega; comprobar cambios de intención y foco antes de cualquier pegado o Enter.
- [x] Usar notificaciones WinRT con identidad e icono propios de Vozbit, sin recurrir a PowerShell ni depender de la carpeta del ejecutable.
- [x] Reproducir los casos con chats y ventanas locales aisladas, texto largo, cierre del destino, cancelación y notificaciones; conservar diseño, historial y ajustes. 62 pruebas unitarias, 36 comprobaciones estáticas, cinco pruebas de escritorio y tres mutaciones seleccionadas aprobadas. Comprobación de este contexto, sin revisión independiente.
- [x] Compilar y verificar el paquete y el ejecutable interno; dejar abierta la app con sus ajustes y registrar hallazgos y límites. Publicar únicamente después de confirmar los tamaños y las huellas de los archivos en GitHub.

## Aprendizaje automático 0.6.6 — corrección autorizada

Reproducido: la prueba normal detecta seis correcciones; la edición inmediata falla con `initial-target` porque ya no existe el texto original cuando arranca PowerShell. Ajustes del usuario activados y firmas correctas. El usuario autoriza corregir y probar; revisión en este contexto, sin agentes.

- [x] Conservar antes del pegado la identidad exacta del campo y la ubicación del fragmento, para observarlo aunque se haya corregido antes de arrancar el proceso.
- [x] Evitar barridos ambiguos de toda la ventana cuando hay un campo identificado, y comunicar los fallos de observación o guardado.
- [x] Comprobar detección inmediata y tardía, varias correcciones, chats y editores nativos; verificar alias persistido, evento de actualización y notificación.
- [x] Compilar 0.6.6, verificar CRC32, los 32 archivos y la coincidencia del ejecutable interno; abrir la copia verificada sin instalar ni modificar datos personales.
