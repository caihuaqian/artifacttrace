@echo off
REM Playwright MCP Setup Script for Windows
REM Requires: Node.js 21+
REM Usage: setup-playwright-mcp.bat

setlocal enabledelayedexpansion

REM Version of @playwright/mcp to use
set PLAYWRIGHT_MCP_VERSION=latest

REM CDP endpoint port
set CDP_PORT=9222

REM Chrome user data directory
set CHROME_USER_DATA=%TEMP%\chrome-cdp-profile

echo === Playwright MCP Setup ===

REM Check Node.js version
:check_nodejs
where node >nul 2>&1
if errorlevel 1 (
    echo [ERROR] Node.js is not installed
    echo Please install Node.js 21+ first:
    echo   Download from: https://nodejs.org/
    echo   Or use winget: winget install OpenJS.NodeJS.LTS
    exit /b 1
)

for /f "tokens=1 delims=v." %%v in ('node -v') do set NODE_MAJOR=%%v
if %NODE_MAJOR% LSS 21 (
    echo [WARN] Node.js version is too old, recommended 21+
) else (
    echo [OK] Node.js !NODE_MAJOR!.x
)

REM Check npx
where npx >nul 2>&1
if errorlevel 1 (
    echo [ERROR] npx is not available
    exit /b 1
)
echo [OK] npx available

REM Check Chrome
:check_chrome
set CHROME_PATH=
if exist "C:\Program Files\Google\Chrome\Application\chrome.exe" (
    set CHROME_PATH=C:\Program Files\Google\Chrome\Application\chrome.exe
)
if exist "C:\Program Files (x86)\Google\Chrome\Application\chrome.exe" (
    set CHROME_PATH=C:\Program Files (x86)\Google\Chrome\Application\chrome.exe
)

if "%CHROME_PATH%"=="" (
    echo [WARN] Chrome not found
    echo Install with: winget install Google.Chrome
    echo Or download from: https://www.google.com/chrome
    set /p INSTALL_CHROME="Install Chrome now? (y/n): "
    if /i "!INSTALL_CHROME!"=="y" (
        winget install Google.Chrome
        REM Re-check after installation
        if exist "C:\Program Files\Google\Chrome\Application\chrome.exe" (
            set CHROME_PATH=C:\Program Files\Google\Chrome\Application\chrome.exe
        ) else (
            echo [ERROR] Chrome installation failed
            exit /b 1
        )
    ) else (
        exit /b 1
    )
) else (
    echo [OK] Chrome installed at %CHROME_PATH%
)

REM Start Chrome with CDP
:start_chrome_cdp
echo Starting Chrome with remote debugging on port %CDP_PORT%...

REM Kill existing Chrome CDP processes
taskkill /F /IM chrome.exe /FI "WINDOWTITLE eq Chrome DevTools*" >nul 2>&1

REM Wait a moment
timeout /t 1 /nobreak >nul

REM Create user data directory
if not exist "%CHROME_USER_DATA%" mkdir "%CHROME_USER_DATA%"

REM Start Chrome in background
start "" "%CHROME_PATH%" --remote-debugging-port=%CDP_PORT% --user-data-dir="%CHROME_USER_DATA%"

REM Wait for Chrome to start
echo Waiting for Chrome CDP endpoint...
set CDP_READY=0
for /L %%i in (1,1,10) do (
    curl -s http://127.0.0.1:%CDP_PORT%/json/version >nul 2>&1
    if !errorlevel! equ 0 (
        set CDP_READY=1
        echo [OK] Chrome CDP ready on port %CDP_PORT%
        goto :run_playwright_mcp
    )
    timeout /t 1 /nobreak >nul
)

if %CDP_READY% equ 0 (
    echo [ERROR] Chrome CDP endpoint not responding
    exit /b 1
)

REM Run playwright/mcp
:run_playwright_mcp
echo Running @playwright/mcp@%PLAYWRIGHT_MCP_VERSION%...

REM Pre-cache the package
echo Downloading/caching @playwright/mcp...
npx --yes @playwright/mcp@%PLAYWRIGHT_MCP_VERSION% --help >nul 2>&1

echo.
echo === Setup Complete ===
echo.
echo To use Playwright MCP:
echo   npx @playwright/mcp@%PLAYWRIGHT_MCP_VERSION% --cdp-endpoint http://127.0.0.1:%CDP_PORT%
echo.
echo To stop Chrome CDP:
echo   taskkill /F /IM chrome.exe
echo.
echo Press Ctrl+C to stop the MCP server...
echo.

REM Run the actual MCP command
npx @playwright/mcp@%PLAYWRIGHT_MCP_VERSION% --cdp-endpoint http://127.0.0.1:%CDP_PORT%

REM Cleanup
:cleanup
echo Cleaning up...
taskkill /F /IM chrome.exe >nul 2>&1
endlocal