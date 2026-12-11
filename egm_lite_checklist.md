# Dictado local anticipado — ejecución aprobada

Base: `2bd55b58139cb87e6573ce08ca59f92ae4a8b9f2`. El usuario aprobó implementar la propuesta local manteniendo Parakeet, probar párrafos largos y dejar la app abierta. Los cambios previos de interfaz 0.6.0 y `concepts_brief.md` se conservan; no se incluyen como cambios nuevos de este trabajo.

- [x] Trabajador Parakeet residente, protocolo PCM local y compilación reproducible; mismos pesos y decodificador.
- [x] Anticipar ventanas con contexto, verificar muestras completas y reconciliar solapamientos; volver al reconocimiento completo si no se puede unir con seguridad.
- [x] Entrega completa por pegado, respetando destino, cancelación y ajuste de portapapeles.
- [x] Pruebas de límites, cancelación, dictados largos naturales y entrega real en un editor; medir espera tras terminar y comparar con el reconocimiento anterior.
- [x] Compilar ejecutable e instalador, documentar resultados y limitaciones reales y dejar la nueva app abierta.

Publicación autorizada posteriormente por el usuario: subir los cambios aprobados y publicar la actualización 0.6.1 con el instalador comprobado. La propuesta de destino entre pestañas se analiza por separado y todavía no se implementa.

Registro: diagnóstico previo en `docs/55_INVESTIGACION_LATENCIA_VOZBIT.md`; se conserva la ruta antigua como recuperación ante errores. No se modifica la pastilla ni el diseño aprobado.
