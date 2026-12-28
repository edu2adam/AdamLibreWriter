@echo off
rem ============================================================================
rem  Compila AdamLibreWriter desde Windows y deja el programa en la carpeta dist.
rem
rem  Con doble clic muestra un menu. Desde una consola tambien se puede usar asi:
rem     compilar.bat windows       compilar.bat windows-arm
rem     compilar.bat probar        compilar.bat pruebas
rem
rem  Este archivo no lleva acentos a proposito: la consola de Windows los muestra
rem  mal segun como este configurada.
rem ============================================================================
setlocal EnableExtensions DisableDelayedExpansion
title Compilar AdamLibreWriter
cd /d "%~dp0"

set "PF86=%ProgramFiles(x86)%"
set "INSTALADOR=%PF86%\Microsoft Visual Studio\Installer"
set "RUST_MINIMO=95"

rem La version sale de Cargo.toml.
set "VERSION="
for /f "tokens=2 delims== " %%v in ('findstr /b /c:"version = " Cargo.toml') do if not defined VERSION set "VERSION=%%~v"
if not defined VERSION (
    echo No se encontro la version en Cargo.toml.
    exit /b 1
)
set "NOMBRE=AdamLibreWriter-v%VERSION%"

if "%~1"=="" goto menu
set "TAREA="
for %%t in (windows windows-arm probar pruebas) do if /i "%~1"=="%%t" set "TAREA=%%t"
if not defined TAREA (
    echo No conozco la opcion "%~1".
    echo Opciones: windows, windows-arm, probar, pruebas
    exit /b 1
)
call :%TAREA%
exit /b %errorlevel%


:menu
cls
echo.
echo   AdamLibreWriter %VERSION%
echo   ------------------------------------------
echo   1. Compilar para Windows (Intel y AMD)
echo   2. Compilar para Windows ARM
echo   3. Compilar y abrir el programa
echo   4. Ejecutar las pruebas automaticas
echo   0. Salir
echo.
set "OPCION="
set /p "OPCION=  Elegi una opcion: "
if not defined OPCION exit /b 0
set "OPCION=%OPCION:"=%"
set "TAREA="
if "%OPCION%"=="0" exit /b 0
if "%OPCION%"=="1" set "TAREA=windows"
if "%OPCION%"=="2" set "TAREA=windows-arm"
if "%OPCION%"=="3" set "TAREA=probar"
if "%OPCION%"=="4" set "TAREA=pruebas"
if not defined TAREA goto menu
echo.
call :%TAREA%
echo.
pause
goto menu


:windows
call :titulo "Windows (Intel y AMD)"
call :hay_rust || exit /b 1
call :hay_msvc x64 || exit /b 1
call :compilar_exe x86_64-pc-windows-msvc windows
exit /b %errorlevel%

:windows-arm
call :titulo "Windows ARM"
call :hay_rust || exit /b 1
call :hay_msvc arm64 || exit /b 1
call :compilar_exe aarch64-pc-windows-msvc windows-arm64
exit /b %errorlevel%

:compilar_exe
rem %1: sistema segun Rust. %2: final del nombre del archivo.
call :destino_rust %1 || exit /b 1
rem Incluye en el .exe la biblioteca de C de Microsoft, para que funcione en cualquier
rem Windows aunque no tenga instalado el "Visual C++ Redistributable".
set "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS=-C target-feature=+crt-static"
set "CARGO_TARGET_AARCH64_PC_WINDOWS_MSVC_RUSTFLAGS=-C target-feature=+crt-static"
rem El ajuste fino de Cargo.toml (LTO) hace que el ultimo paso tarde varios minutos y
rem parezca trabado. Se deja para las versiones que publica GitHub.
set "CARGO_PROFILE_RELEASE_LTO=off"
set "CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16"
echo La primera vez puede tardar bastante. Las siguientes son mucho mas rapidas.
echo.
cargo build --release --locked --bin AdamLibreWriter --target %1 || (
    call :error "La compilacion fallo. El motivo esta en los mensajes de arriba."
    exit /b 1
)
call :entregar "target\%1\release\AdamLibreWriter.exe" "%NOMBRE%-%2.exe"
exit /b %errorlevel%

:probar
call :windows || exit /b 1
start "" "dist\%NOMBRE%-windows.exe"
exit /b 0

:pruebas
call :titulo "Pruebas automaticas"
call :hay_rust || exit /b 1
call :hay_msvc x64 || exit /b 1
cargo test --locked || (
    call :error "Alguna prueba fallo. El detalle esta arriba."
    exit /b 1
)
echo.
echo   Todas las pruebas pasaron.
exit /b 0

:hay_rust
set "RUST="
for /f "tokens=2" %%v in ('rustc --version 2^>nul') do set "RUST=%%v"
if not defined RUST (
    call :error "Falta Rust. Se instala desde https://rustup.rs"
    exit /b 1
)
for /f "tokens=2 delims=." %%v in ("%RUST%") do set "RUST_MENOR=%%v"
if %RUST_MENOR% LSS %RUST_MINIMO% (
    call :error "Rust %RUST% es viejo: hace falta 1.%RUST_MINIMO% o posterior. Ejecuta: rustup update"
    exit /b 1
)
exit /b 0

:hay_msvc
rem %1: x64 o arm64. Incluye las versiones Insiders de Visual Studio.
set "MSVC="
if exist "%INSTALADOR%\vswhere.exe" (
    pushd "%INSTALADOR%"
    for /f "delims=" %%f in ('.\vswhere.exe -prerelease -products * -find VC\Tools\MSVC\**\lib\%1\libcmt.lib') do set "MSVC=%%f"
    popd
)
if defined MSVC exit /b 0
if "%1"=="arm64" (
    call :error "Falta el componente de ARM64 de Visual Studio."
    echo           Abri "Visual Studio Installer", toca Modificar y, en Componentes
    echo           individuales, busca ARM64. Marca "Herramientas de compilacion de
    echo           MSVC para ARM64/ARM64EC", la mas reciente.
) else (
    call :error "Faltan las herramientas de C++ de Visual Studio."
    echo           Abri "Visual Studio Installer", toca Modificar y marca
    echo           "Desarrollo para el escritorio con C++".
)
exit /b 1

:destino_rust
rustup target list --installed | findstr /x /c:"%1" >nul
if not errorlevel 1 exit /b 0
echo Agregando a Rust el sistema %1...
rustup target add %1 || (
    call :error "No se pudo descargar. Revisa la conexion a Internet."
    exit /b 1
)
exit /b 0

:titulo
echo.
echo ===== %~1 =====
exit /b 0

:error
echo   [ERROR] %~1
exit /b 0

:entregar
rem %1: archivo compilado. %2: nombre final en dist.
if not exist dist mkdir dist
copy /y "%~1" "dist\%~2" >nul
if errorlevel 1 (
    call :error "Compilo bien, pero no se pudo copiar a dist\%~2. Si lo tenes abierto, cerralo."
    exit /b 1
)
echo.
echo   Listo: dist\%~2
exit /b 0
