@echo off
setlocal
set "VCVARS=C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat"
if not exist "%VCVARS%" (
    echo [ERROR] Visual Studio C++ environment not found: %VCVARS%
    exit /b 1
)
call "%VCVARS%" >nul
if errorlevel 1 exit /b 1
pushd "%~dp0.."
if exist "%ProgramFiles%\nodejs\node.exe" (
    "%ProgramFiles%\nodejs\node.exe" scripts\gpui-workspace.mjs --embedded-ai %*
) else (
    node scripts\gpui-workspace.mjs --embedded-ai %*
)
set "LUM_EXIT_CODE=%ERRORLEVEL%"
popd
exit /b %LUM_EXIT_CODE%
