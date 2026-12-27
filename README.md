<div align="center">
  <img src="app/src-tauri/icons/icon.png" alt="Icono de Vozbit" width="88">

  # Vozbit

  **Dictado local para Windows. Habla y recibe el texto donde está tu cursor.**

  [**Descargar Vozbit**](https://github.com/yordy-dev/vozbit/releases/latest) · [Novedades de 0.6.8](docs/71_RELEASE_0.6.8.md) · [Reportar un problema](https://github.com/yordy-dev/vozbit/issues/new)
</div>

## Empieza a dictar

1. Descarga y ejecuta el **instalador x64** en Windows 10 u 11. Incluye Parakeet Ultra, Whisper base y WebView2. Ocupa aproximadamente 1 GB.
2. Abre Vozbit y elige el **micrófono** y el **motor de voz** desde Inicio.
3. Coloca el cursor en un chat, documento o editor compatible. Pulsa **Ctrl + Shift + Espacio**, habla y pulsa de nuevo para terminar. Puedes cambiar el atajo o usar el modo de mantener pulsado en **Ajustes → Dictado**.
4. Cuando la pastilla pase de verde a naranja, Vozbit estará procesando el audio. Después insertará el texto. Si el destino ya no está disponible, podrás copiarlo desde Vozbit.

**Cancelar un dictado** usa **Ctrl + Alt + Esc** por defecto. El envío con Enter es opcional y se activa en **Ajustes → Texto y diccionario**.

## Así se ve la interfaz

| Inicio | Diccionario |
| :---: | :---: |
| <img src="docs/media/inicio.png" width="320" alt="Inicio de Vozbit con el atajo y los selectores de micrófono y motor de voz"> | <img src="docs/media/diccionario.png" width="320" alt="Diccionario de Vozbit con un campo para añadir términos y el estado del aprendizaje"> |

<details>
<summary>Ver Ajustes, Apariencia y el recorrido animado</summary>

**Ajustes de dictado**

![Pantalla de Ajustes con los atajos, el modo de grabación, el micrófono y el idioma](docs/media/ajustes.png)

**Apariencia**

![Tema de la interfaz, acento y vista previa de la pastilla flotante](docs/media/apariencia.png)

**Recorrido por Inicio, selector de motor y Diccionario**

![Recorrido de Vozbit que abre el selector de motor y el diccionario](docs/media/recorrido.gif)

</details>

## Qué puedes hacer

- **Dictar al cambiar de ventana.** Vozbit recuerda el último campo que elegiste. Si seleccionas otro campo editable mientras hablas, ese puede convertirse en el destino. El pegado depende de que Windows y el editor permitan acceder al campo.
- **Recuperar lo dictado.** Si Vozbit no puede confirmar la inserción, ofrece copiar el resultado. También puedes copiar cada dictado automáticamente y consultar el historial en **Ajustes → Aplicación y datos → Textos guardados**.
- **Enseñar palabras.** Añade nombres y términos desde **Diccionario**. Con **Aprender de mis correcciones** activado, corrige una palabra en el mismo campo donde se pegó. En editores compatibles, Vozbit puede guardar esa corrección y avisarte.
- **Revisar el aprendizaje.** Diccionario muestra las correcciones recientes y permite deshacer una regla aprendida. Las correcciones dependientes de una frase se aplican solo en ese contexto.
- **Dictar literalmente.** El atajo de dictado literal conserva la salida del motor durante ese dictado, sin formato adicional ni reglas del diccionario. Puedes cambiar el atajo en **Ajustes → Dictado**.
- **Ajustar la salida.** Configura puntuación y mayúsculas, números en cifras, operadores matemáticos y espacio final en **Texto y diccionario**. En **Apariencia** puedes elegir tema, acento y posición de la pastilla.

El audio se procesa en tu equipo y puedes usar Vozbit sin cuenta. El **Modo privado** pausa el historial, el aprendizaje y la conservación del último audio para reprocesarlo.

## Desarrollo y soporte

- [Arquitectura, compilación y pruebas](app/README.md)
- [Notas de versión y sumas de verificación](docs/README.md)
- [Licencias de los componentes de terceros](app/src-tauri/resources/THIRD_PARTY_LICENSES.txt)

Si reportas un problema, incluye la versión de Vozbit, tu versión de Windows, el motor seleccionado y los pasos para reproducirlo. Puedes adjuntar el informe de **Ajustes → Aplicación y datos → Informe para soporte**.
