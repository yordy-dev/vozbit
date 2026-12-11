# Trabajador local Parakeet

`parakeet_worker.cpp` mantiene cargados Parakeet Ultra Q8 y Silero VAD. Recibe PCM mono de 16 kHz por entrada estándar y devuelve JSON con texto y tiempos. No abre micrófonos, puertos ni conexiones externas. Usa el decodificador original; no modifica ni reentrena los pesos.

El ejecutable distribuido está en `../src-tauri/resources/parakeet/vozbit-parakeet-worker.exe`. La aplicación comprueba su SHA-256 antes de iniciarlo. El audio en ventanas, su unión y la recuperación por audio completo están en `../src-tauri/src/parakeet*.rs`.

## Reconstrucción del binario

Requiere parakeet.cpp **v0.6.1** y sus bibliotecas estáticas compiladas con MinGW x64, además de `g++` del mismo entorno. El script acepta rutas explícitas para que no dependa de la carpeta privada de investigación:

```powershell
./build-parakeet-worker.ps1 -Source C:/dev/parakeet.cpp -Build C:/dev/parakeet-build -Compiler C:/msys64/mingw64/bin/g++.exe
```

El script muestra la huella resultante. Si se reconstruye el motor con otra cadena de compilación, revisar y actualizar `WORKER_SHA256` en `src-tauri/src/parakeet.rs` antes de compilar la app. La licencia de parakeet.cpp se distribuye junto al motor.

## Verificación

`cargo test --lib` desde `src-tauri` ejecuta las pruebas de integridad de ventanas, uniones, cancelación y formato. Las pruebas interactivas se ejecutan explícitamente:

```powershell
pwsh -File app/tests/make-dictation-fixtures.ps1
cargo test --manifest-path app/src-tauri/Cargo.toml long_paragraphs_keep_quality_and_reduce_release_wait -- --ignored --nocapture --test-threads=1
cargo test --manifest-path app/src-tauri/Cargo.toml complete_long_paragraph_reaches_the_real_editor -- --ignored --nocapture --test-threads=1
```

La primera prueba compara audios sintéticos largos, alimentados al ritmo real, con el reconocimiento completo del mismo modelo. La segunda abre un editor desechable para comprobar el texto completo y la conservación del portapapeles. Con `VOZBIT_PASTE_BROWSER=1` usa un perfil aislado de Chrome y una página local. No envía mensajes ni utiliza grabaciones personales. Estas pruebas requieren una sesión de escritorio disponible para la interacción.
