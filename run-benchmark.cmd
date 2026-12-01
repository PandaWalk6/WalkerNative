@echo off
rem Starts the program with the settings in benchmark-settings.txt: build\victory.exe if it is there, otherwise the
rem one you built from source\ (source\target\diag\victory.exe).
rem Usage: run-benchmark.cmd "<full path to your own copy of the game's executable>" [series-s ^| series-x]
rem The console profile is series-s unless the second argument says series-x; for series-x the lines of
rem benchmark-settings-series-x.txt are applied on top.
rem The cache and the frame-time traces go into folders next to this file.
setlocal
if "%~1"=="" (
  echo Usage: %~nx0 "path\to\game executable" [series-s ^| series-x]
  exit /b 2
)
set "PROFILE=%~2"
if "%PROFILE%"=="" set "PROFILE=series-s"
if /i not "%PROFILE%"=="series-s" if /i not "%PROFILE%"=="series-x" (
  echo Unknown console profile "%PROFILE%": use series-s or series-x
  exit /b 2
)
set "PROGRAM=%~dp0build\victory.exe"
if not exist "%PROGRAM%" set "PROGRAM=%~dp0source\target\diag\victory.exe"
if not exist "%PROGRAM%" (
  echo No program found: see README.md for how to build it
  exit /b 3
)
for /f "usebackq eol=# tokens=1,* delims==" %%A in ("%~dp0benchmark-settings.txt") do set "%%A=%%B"
if /i "%PROFILE%"=="series-x" for /f "usebackq eol=# tokens=1,* delims==" %%A in ("%~dp0benchmark-settings-series-x.txt") do set "%%A=%%B"
set "VICTORY_CACHE_DIR=%~dp0cache-%PROFILE%"
set "VICTORY_PRESENT_TRACE_DIR=%~dp0frame-meter"
if not exist "%VICTORY_CACHE_DIR%" mkdir "%VICTORY_CACHE_DIR%"
if not exist "%~dp0frame-meter" mkdir "%~dp0frame-meter"
"%PROGRAM%" run "%~1" --execute --console %PROFILE%
exit /b %errorlevel%
