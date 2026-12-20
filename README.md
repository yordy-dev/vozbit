<div align="center">
  <img src="app/src-tauri/icons/icon.png" alt="Icono de Vozbit" width="104" />

  # Vozbit

  **Dicta en cualquier aplicación de Windows y recibe texto listo para usar.**

  [![Versión](https://img.shields.io/github/v/release/yordy-dev/vozbit?display_name=tag&style=flat-square&color=35b75a)](https://github.com/yordy-dev/vozbit/releases/latest)
  ![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-1676d2?style=flat-square)
  ![Procesamiento local](https://img.shields.io/badge/transcripción-local-238636?style=flat-square)

  [**Descargar Vozbit**](https://github.com/yordy-dev/vozbit/releases/latest) · [Ver todas las versiones](https://github.com/yordy-dev/vozbit/releases) · [Reportar un problema](https://github.com/yordy-dev/vozbit/issues/new)
</div>

![Demostración breve de Vozbit](docs/media/vozbit-demo.gif)

<div align="center">
  <a href="docs/media/vozbit-demo.mp4">Ver la demostración en video</a>
</div>

## ¿Qué es Vozbit?

Vozbit es una aplicación de dictado local para Windows. Convierte tu voz en texto y lo entrega en el campo donde estás escribiendo: chats, documentos, formularios o editores de código. No requiere una cuenta y los motores de transcripción se ejecutan en tu equipo.

## ¿Para qué puedes usarlo?

- **Mensajes y documentos:** dicta párrafos sin cambiar de aplicación.
- **Código y contenido técnico:** usa el diccionario personal para nombres, comandos y términos frecuentes.
- **Apuntes y trabajo diario:** recupera dictados anteriores desde el historial local.
- **Ecuaciones y números:** activa el formato de números y símbolos matemáticos para expresiones dictadas.
- **Palabras propias:** enseña correcciones manualmente o permite que Vozbit detecte cambios claros después de un dictado.

## Así se ve Vozbit

Las siguientes capturas corresponden a 0.5.13. En 0.6.7, Inicio reúne el micrófono y el motor de voz en una tarjeta, con Diccionario debajo y las opciones secundarias en Ajustes.

| Inicio compacto | Historial local | Diccionario personal |
| --- | --- | --- |
| ![Pantalla principal compacta de Vozbit](docs/screenshots/v0.5.13/inicio-v0513.png) | ![Historial local de Vozbit](docs/screenshots/v0.5.13/historial-v0513.png) | ![Diccionario personal de Vozbit](docs/screenshots/v0.5.13/diccionario-v0513.png) |

El indicador de grabación y procesamiento se mantiene separado de la ventana principal: [ver demostración](docs/media/vozbit-indicator-demo.gif).

### Apariencias

En Ajustes puedes elegir **Sistema, Claro u Oscuro**, y personalizar el acento con un color único o un degradado. Los colores del indicador flotante conservan su significado: grabación, procesamiento y error.

## Cómo se usa

1. **Coloca el cursor.** Haz clic en el campo donde quieres recibir el texto.
2. **Activa el dictado.** Pulsa `Ctrl + Shift + Space` o el atajo que hayas configurado.
3. **Habla con normalidad.** El indicador verde confirma que Vozbit está escuchando.
4. **Finaliza el dictado.** Vuelve a usar el atajo; la onda naranja muestra el procesamiento local.
5. **Recibe el texto.** Vozbit conserva el último campo elegido explícitamente, también antes de iniciar el dictado. Consultar otra aplicación conserva el destino; elegir otro campo lo cambia. Si Windows no permite confirmar el pegado, el dictado queda disponible para recuperarlo.

## Ventajas

| Ventaja | Qué significa para ti |
| --- | --- |
| Transcripción local | El audio se procesa en tu computadora con Parakeet Ultra o Whisper base. |
| Sin cuenta | Puedes instalar y usar Vozbit sin registro. |
| Uso global | El atajo funciona mientras trabajas en otras aplicaciones compatibles. |
| Interfaz compacta | La ventana principal ocupa poco espacio y Configuración se amplía solo cuando la necesitas. |
| Recuperación | El último resultado y el historial local permiten recuperar texto si la entrega falla. |
| Diccionario personal | Puedes guardar términos propios y revisar correcciones aprendidas. |

## Funciones principales

### Dictado y entrega

- Atajos globales configurables para transcribir, cancelar, reprocesar y agregar una palabra seleccionada.
- Selección de micrófono y motor de voz desde Inicio. El idioma se elige en Ajustes.
- Entrega al campo elegido mediante funciones locales de Windows, con recuperación de ventanas y pestañas compatibles, sin extensiones.
- Indicador flotante para grabación, procesamiento, finalización y errores.
- Reprocesamiento del último audio y copia automática opcional al portapapeles.
- Envío con Enter opcional después del pegado confirmado; apagado por defecto.
- Tarjeta de recuperación contextual únicamente cuando Windows no puede entregar o confirmar el texto.

### Transcripción y formato

- Parakeet Ultra y Whisper base como motores locales seleccionables.
- Parakeet residente: comienza a reconocer durante la grabación y entrega el párrafo completo al terminar. Se conservan el modelo y el decodificador; una unión dudosa se recupera con el audio completo.
- Pegado completo en una sola operación, con comprobación del contenido cuando el editor la permite.
- Detección de voz con Silero VAD.
- Corrección de texto, espacio final y formato de números configurables.
- Conversión opcional de expresiones matemáticas dictadas a símbolos.

### Historial y diccionario

- Historial local con búsqueda, favoritos y límite configurable.
- Modo privado para dictar sin historial, aprendizaje ni audio disponible para reprocesar.
- Diccionario de términos y reemplazos personalizados.
- Aprendizaje opcional de correcciones realizadas después del dictado.
- Diccionario compacto de términos manuales y aprendidos, con eliminación mediante la X de cada término.
- Respaldo local y diagnóstico exportable sin incluir audio ni texto dictado.

## Descargar y empezar

1. Descarga la [versión más reciente](https://github.com/yordy-dev/vozbit/releases/latest).
2. Ejecuta `Vozbit_0.6.7_x64-setup.exe`.
3. Abre Vozbit y usa la guía inicial si quieres probar el dictado.
4. Elige el micrófono y el motor local en **Inicio**.
5. Coloca el cursor en un campo de texto y pulsa `Ctrl + Shift + Space`.

> [!NOTE]
> El instalador incluye los motores, los modelos locales y WebView2 para funcionar sin descargas adicionales durante la instalación. Por eso el archivo ocupa aproximadamente 1 GB.

> [!WARNING]
> El instalador actual no tiene firma digital. Windows puede mostrar una advertencia de editor desconocido. Descárgalo únicamente desde este repositorio y compara su SHA-256 con `SHA256SUMS-v0.6.7.txt`, incluido en la Release.

Los resultados medidos del procesamiento están en el [informe de 0.6.3](docs/61_PROCESAMIENTO_Y_ENTER_0.6.3.md). Son pruebas concretas, no una garantía de latencia o precisión para cualquier equipo.

Los ajustes del destino del dictado y la identidad de las notificaciones se detallan en [la corrección de 0.6.5](docs/63_DESTINO_Y_NOTIFICACIONES_0.6.5.md).

La corrección del aprendizaje está documentada en [la entrega de 0.6.6](docs/64_APRENDIZAJE_VERIFICADO_0.6.6.md).

## Requisitos y compatibilidad

- Windows 10 u 11 de 64 bits.
- Micrófono reconocido por Windows.
- Aproximadamente 2 GB libres para la instalación y los archivos temporales.
- Más memoria y CPU disponibles mejoran la velocidad de los modelos locales.

Vozbit no ofrece actualmente versiones para macOS o Linux.

## Privacidad

Vozbit no requiere una cuenta. Whisper y Parakeet procesan el audio localmente. El historial guarda texto en el equipo y puede desactivarse; el modo privado tampoco conserva historial, aprendizaje ni el último audio para reprocesar.

El aprendizaje de correcciones es opcional y completamente local. Después de entregar un dictado, Vozbit observa durante un máximo de 2 minutos únicamente ese mismo campo, incluso si corriges antes de que termine de arrancar el observador y detecta sustituciones claras de una palabra. La forma correcta se guarda en el diccionario y la variante reconocida se corrige en futuros dictados. No observa campos de contraseña ni utiliza servicios de IA para aprender. Corrige la palabra en el mismo campo donde se pegó el dictado y deja de escribir aproximadamente un segundo; el aviso confirma el guardado. Se detiene al iniciar otro dictado o al desactivar el aprendizaje. Los editores que no exponen el texto mediante accesibilidad no admiten aprendizaje automático.

<details>
<summary><strong>Desarrollo local</strong></summary>

### Preparación

Se requieren Node.js, Rust y los prerrequisitos de escritorio de Tauri para Windows.

Descarga y verifica los modelos fijados para el proyecto:

```powershell
.\scripts\fetch-models.ps1
```

Instala las dependencias y ejecuta el frontend:

```powershell
cd app
npm ci
npm run dev
```

### Compilación

```powershell
cd app
npm run build
npm run tauri -- build --bundles nsis
```

Los modelos grandes se distribuyen como recursos de las [Releases](https://github.com/yordy-dev/vozbit/releases). `fetch-models.ps1` descarga las versiones fijadas y comprueba sus hashes SHA-256.

El trabajador nativo de Parakeet se distribuye junto a su código y las [instrucciones para reconstruirlo](app/native/README.md).

### Recursos del README

- Capturas: `docs/images/`
- GIF y videos: `docs/media/`

</details>

## Solución de problemas

- **No se oye el dictado:** revisa el micrófono elegido y los permisos de micrófono de Windows.
- **El atajo no responde:** comprueba que otra aplicación no use la misma combinación.
- **El texto no aparece en el campo:** revisa el modo de entrega; Vozbit muestra una tarjeta temporal de recuperación para copiarlo sin llenar Inicio permanentemente.
- **El motor local no está listo:** vuelve a comprobar sus archivos desde Configuración o ejecuta `fetch-models.ps1` al compilar desde el código.
- **La transcripción tarda:** Parakeet Ultra prioriza precisión y puede necesitar más tiempo en equipos con menos CPU o memoria disponible.

## Ayuda y contribución

Si encuentras un error, [abre una incidencia](https://github.com/yordy-dev/vozbit/issues/new) e incluye:

- Versión de Vozbit y de Windows.
- Motor de transcripción seleccionado.
- Pasos exactos para reproducir el problema.
- Resultado esperado y resultado obtenido.
- Captura o video, siempre que no exponga información privada.

## Componentes y licencia

Los motores y modelos de terceros conservan sus propias licencias y atribuciones, incluidas en `app/src-tauri/resources/THIRD_PARTY_LICENSES.txt` y en los recursos correspondientes. El código de Vozbit está visible públicamente, pero todavía no tiene una licencia general de reutilización.
