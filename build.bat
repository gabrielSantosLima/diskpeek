@echo off
setlocal
call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" >nul
if errorlevel 1 (
    echo [erro] Falha ao inicializar o ambiente MSVC ^(vcvars64^).
    exit /b 1
)
cargo +stable-x86_64-pc-windows-msvc build --release %*
