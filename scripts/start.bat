@echo off
REM ArtifactTrace 启动脚本
REM
REM 用法:
REM   start.bat           正常启动
REM   start.bat --debug   调试模式（详细日志）

cd /d "%~dp0"

if not exist ".at\settings.json" (
    echo Error: .at\settings.json not found
    echo Please ensure settings.json exists in .at\ directory
    exit /b 1
)

if "%1"=="--debug" (
    set RUST_LOG=debug
    echo Starting with debug logging...
) else (
    set RUST_LOG=info
)

at.exe serve -s .at\settings.json