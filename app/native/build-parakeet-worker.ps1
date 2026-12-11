param(
    [string]$Source = "$PSScriptRoot/../../analysis/tools/parakeet-src-v0.6.1",
    [string]$Build = "$PSScriptRoot/../../analysis/tools/parakeet-build-preload",
    [string]$Compiler = "$PSScriptRoot/../../analysis/tools/msys2-portable/msys64/mingw64/bin/g++.exe"
)
$ErrorActionPreference = 'Stop'
# Build the upstream static libraries using their CMake configuration before running this script.
$sourcePath = (Resolve-Path -LiteralPath $Source).Path
$buildPath = (Resolve-Path -LiteralPath $Build).Path
$env:PATH = (Split-Path -Parent (Resolve-Path -LiteralPath $Compiler).Path) + ';' + $env:PATH
$output = Join-Path $PSScriptRoot '../src-tauri/resources/parakeet/vozbit-parakeet-worker.exe'
$arguments = @('-std=c++17', '-O3', '-DNDEBUG', '-static', '-static-libgcc', '-static-libstdc++',
    '-I', "$sourcePath/include", '-I', "$sourcePath/src", '-I', "$sourcePath/third_party/ggml/include",
    "$PSScriptRoot/parakeet_worker.cpp", '-o', $output,
    "$buildPath/libparakeet.a", "$buildPath/third_party/ggml/src/ggml.a",
    "$buildPath/third_party/ggml/src/ggml-cpu.a", "$buildPath/third_party/ggml/src/ggml-base.a",
    '-lkernel32', '-luser32', '-lgdi32', '-lwinspool', '-lshell32', '-lole32', '-loleaut32',
    '-luuid', '-lcomdlg32', '-ladvapi32')
& $Compiler @arguments
if ($LASTEXITCODE -ne 0) { throw 'No se pudo compilar el trabajador Parakeet' }
Get-FileHash -LiteralPath $output -Algorithm SHA256
