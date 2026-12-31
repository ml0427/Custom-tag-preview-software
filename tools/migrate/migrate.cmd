@echo off
setlocal
where py >nul 2>nul
if errorlevel 1 (
    python -I -B "%~dp0migrate.py" %*
) else (
    py -3 -I -B "%~dp0migrate.py" %*
)
exit /b %errorlevel%
