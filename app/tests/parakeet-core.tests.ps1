$ErrorActionPreference='Stop'
$working=(Get-Location).Path
$root=if(Test-Path (Join-Path $working 'app/src-tauri/src/parakeet_core.rs')){$working}else{(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path}
$output=Join-Path $root 'analysis/parakeet-core-tests.exe'
[void](New-Item -ItemType Directory -Force -Path (Split-Path -Parent $output))
$compiler=if($env:RUSTC){$env:RUSTC}else{'rustc'}
& $compiler --test (Join-Path $root 'app/src-tauri/src/parakeet_core.rs') -o $output
if($LASTEXITCODE -ne 0){exit $LASTEXITCODE}
& $output
exit $LASTEXITCODE
