@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0"
title OpenCode Custom Theme

if not exist "target\release\opencode-custom-theme.exe" (
  echo [*] Release binary missing - building first run... / Chua co binary, dang build lan dau...
  cargo build --release || goto :err
)

REM Direct CLI mode when arguments are passed (e.g. "opencode custom theme.bat" status)
if not "%~1"=="" (
  "target\release\opencode-custom-theme.exe" %*
  exit /b %ERRORLEVEL%
)

echo ============================================================
echo   Language / Ngon ngu:
echo     1. English
echo     2. Tieng Viet
echo ============================================================
choice /c 12 /n /m "Select / Chon [1-2]: "
if errorlevel 2 goto lang_vi
set "LANG=en"
goto lang_done
:lang_vi
set "LANG=vi"
:lang_done

if "%LANG%"=="vi" goto menu_vi
goto menu_en

:menu_en
cls
echo ============================================================
echo   OPENCODE CUSTOM THEME
echo   Native Desktop GUI theme plugin + TUI presets + CDP daemon
echo ============================================================
echo   1. Build all artifacts  (dist/theme_payload.js + GUI plugin)
echo   2. List & preview themes
echo   3. Apply all TUI themes (and set ember active in tui.json)
echo   4. Install native Desktop GUI plugin only (recommended)
echo   5. Full install         (GUI plugin + TUI + daemon + ONLOGON)
echo   6. Status               (themes / plugin / CDP / media)
echo   7. Verify installation
echo   8. Loading monitor      (live timeline from opencode.log)
echo   9. Uninstall everything
echo   0. Exit
echo ============================================================
choice /c 1234567890 /n /m "Select [0-9]: "
goto dispatch

:menu_vi
cls
echo ============================================================
echo   OPENCODE CUSTOM THEME
echo   Plugin giao dien Desktop chinh chu + TUI + CDP daemon
echo ============================================================
echo   1. Build tat ca         (dist/theme_payload.js + GUI plugin)
echo   2. Xem danh sach va mau theme
echo   3. Ap dung tat ca theme TUI (va dat ember lam mac dinh)
echo   4. Chi cai GUI plugin Desktop (khuyen dung, khong can CDP)
echo   5. Cai day du           (GUI plugin + TUI + daemon + ONLOGON)
echo   6. Trang thai           (themes / plugin / CDP / media)
echo   7. Kiem tra cai dat
echo   8. Theo doi qua trinh tai (timeline truc tiep tu opencode.log)
echo   9. Go cai dat tat ca
echo   0. Thoat
echo ============================================================
choice /c 1234567890 /n /m "Chon [0-9]: "

:dispatch
if errorlevel 10 goto :eof
if errorlevel 9 goto uninstall
if errorlevel 8 goto loading
if errorlevel 7 goto verify
if errorlevel 6 goto status
if errorlevel 5 goto install
if errorlevel 4 goto install_plugin
if errorlevel 3 goto apply
if errorlevel 2 goto themes
if errorlevel 1 goto build
goto menu_en

:build
cls
echo [*] Building payload and native GUI plugin...
"target\release\opencode-custom-theme.exe" build
goto pause_menu

:themes
cls
"target\release\opencode-custom-theme.exe" themes
echo.
"target\release\opencode-custom-theme.exe" preview ember
goto pause_menu

:apply
cls
echo [*] Writing all TUI themes and selecting ember...
"target\release\opencode-custom-theme.exe" apply --all --set
goto pause_menu

:install_plugin
cls
echo [*] Installing native OpenCode Desktop GUI plugin...
"target\release\opencode-custom-theme.exe" install-plugin
goto pause_menu

:install
cls
echo [*] Installing native GUI plugin, TUI themes, and daemon...
"target\release\opencode-custom-theme.exe" install
goto pause_menu

:status
cls
"target\release\opencode-custom-theme.exe" status
goto pause_menu

:verify
cls
"target\release\opencode-custom-theme.exe" verify
goto pause_menu

:loading
cls
echo [*] Loading monitor - Ctrl+C to stop...
"target\release\opencode-custom-theme.exe" loading
goto pause_menu

:uninstall
cls
echo [*] Removing plugin, autostart task, and stopping daemon...
"target\release\opencode-custom-theme.exe" uninstall
goto pause_menu

:pause_menu
echo.
pause
if "%LANG%"=="vi" goto menu_vi
goto menu_en

:err
echo.
echo [!] Build failed. See errors above. / Build that bai. Xem loi o tren.
pause
exit /b 1
