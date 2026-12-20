# Vozbit 0.6.7

## Cambios

- **Inicio.** Micrófono y Motor de voz comparten una tarjeta, con Diccionario debajo. Puedes elegir Parakeet Ultra o Whisper base cuando sus archivos estén disponibles.
- **Dictado.** El atajo de grabación conserva la pantalla y el foco dentro de Vozbit. Si el micrófono elegido falta, Vozbit usa temporalmente el predeterminado y conserva tu elección para la próxima conexión.
- **Recuperación.** Puedes copiar una transcripción pendiente desde la pantalla actual. Los avisos de motor, micrófono y atajos llevan al ajuste correspondiente.
- **Ajustes.** Las ventanas estrechas muestran una categoría a la vez. La edición de atajos tiene confirmación y mantiene la combinación anterior si hay un conflicto. La guía inicial es opcional.

## Comprobaciones

En Windows se comprobó la captura y cancelación con un micrófono real, el cambio de micrófono y motor desde Inicio, y el acceso a Diccionario. En la prueba de entrega, la grabación empezó en ChatGPT web y terminó con el Bloc de notas activo. El navegador recibió los 637 caracteres de la transcripción en un borrador, sin enviar el mensaje.

El instalador x64 incluye los modelos locales. `SHA256SUMS-v0.6.7.txt` permite comprobar la descarga.
