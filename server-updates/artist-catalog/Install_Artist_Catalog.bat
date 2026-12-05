@echo off
setlocal
cd /d "%~dp0"
set "SERVER=%~1"
if not defined SERVER set "SERVER=C:\Nightwell Music\nightwell-music"
if not exist "%SERVER%\app.py" set /p "SERVER=Enter server folder: "
if not exist "%SERVER%\app.py" (
  echo app.py not found. No changes made.
  pause
  exit /b 1
)
if exist "%SERVER%\.venv\Scripts\python.exe" (
  "%SERVER%\.venv\Scripts\python.exe" "%~dp0install_artist_catalog.py" --target "%SERVER%"
) else (
  py -3 "%~dp0install_artist_catalog.py" --target "%SERVER%"
)
if errorlevel 1 echo Installation failed. See output above.
pause
