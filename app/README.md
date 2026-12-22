# Desarrollo de Vozbit

La aplicación de escritorio se compila para **Windows x64**. Consulta el [README principal](../README.md) para descargar un instalador o ver cómo se usa.

## Arquitectura

| Área | Código | Responsabilidad |
| --- | --- | --- |
| Interfaz | [src/](src/) | Inicio, Ajustes, Diccionario y la ventana independiente del indicador. React llama a los comandos de escritorio mediante [api.ts](src/api.ts). |
| Captura y dictado | [src-tauri/src/](src-tauri/src/) | Rust registra los atajos, captura audio y coordina la transcripción, el formato y el resultado. Los puntos de entrada están en [lib.rs](src-tauri/src/lib.rs) y [dictation.rs](src-tauri/src/dictation.rs). |
| Motores locales | [native/](native/) y [recursos](src-tauri/resources/) | El trabajador nativo de Parakeet y las herramientas de Whisper procesan el audio en el equipo. |
| Entrega y datos | [delivery.rs](src-tauri/src/delivery.rs), [learning.rs](src-tauri/src/learning.rs) y [storage.rs](src-tauri/src/storage.rs) | Integración con ventanas de Windows, aprendizaje de correcciones y persistencia local en SQLite. |

El flujo va del atajo a la captura de audio, el motor local y el formato del texto. Al terminar, Vozbit intenta entregar el resultado al campo elegido y lo guarda si está habilitado el historial.

## Ejecutar desde el código

Instala Node.js, Rust y los requisitos de escritorio de Tauri para Windows. Desde la raíz del repositorio, descarga los modelos fijados. El script comprueba su SHA-256.

```powershell
.\scripts\fetch-models.ps1
Set-Location app
npm ci
npm run tauri -- dev
```

Desde `app/`, ejecuta las comprobaciones o genera el instalador NSIS.

```powershell
npm test
npm run tauri -- build --bundles nsis
```

El instalador queda en `src-tauri/target/release/bundle/nsis/`. La [guía del trabajador Parakeet](native/README.md) documenta cómo reconstruir ese ejecutable.

Los [componentes de terceros](src-tauri/resources/THIRD_PARTY_LICENSES.txt) conservan sus licencias. El repositorio de Vozbit no especifica una licencia general de reutilización del código propio.
