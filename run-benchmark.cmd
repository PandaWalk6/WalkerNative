@echo off
rem Starts the program with the settings in benchmark-settings.txt: build\victory.exe if it is there, otherwise the
rem one you built from source\ (source\target\diag\victory.exe).
rem
rem Usage: run-benchmark.cmd "<full path to your own copy of the game's executable>" [series-s ^| series-x] [scripted]
rem   series-s (default) or series-x: the console profile. For series-x the lines of benchmark-settings-series-x.txt
rem     are applied on top.
rem   scripted: replay the scripted input of our prison test run (benchmark-input-scripted.txt). Only with the same
rem     save; your own input is ignored while it is on. Without it YOU play: keyboard and controllers both work.
rem The cache and the frame-time traces go into folders next to this file.
setlocal
if "%~1"=="" (
  echo Usage: %~nx0 "path\to\game executable" [series-s ^| series-x] [scripted]
  exit /b 2
)
set "PROFILE=series-s"
set "SCRIPTED="
for %%O in (%2 %3) do (
  if /i "%%~O"=="series-s" set "PROFILE=series-s"
  if /i "%%~O"=="series-x" set "PROFILE=series-x"
  if /i "%%~O"=="scripted" set "SCRIPTED=1"
)
for %%O in (%2 %3) do (
  if /i not "%%~O"=="series-s" if /i not "%%~O"=="series-x" if /i not "%%~O"=="scripted" (
    echo Unknown option "%%~O": use series-s, series-x, scripted
    exit /b 2
  )
)
set "PROGRAM=%~dp0build\victory.exe"
if not exist "%PROGRAM%" set "PROGRAM=%~dp0source\target\diag\victory.exe"
if not exist "%PROGRAM%" (
  echo No program found: see README.md for how to build it
  exit /b 3
)
for /f "usebackq eol=# tokens=1,* delims==" %%A in ("%~dp0benchmark-settings.txt") do set "%%A=%%B"
if /i "%PROFILE%"=="series-x" for /f "usebackq eol=# tokens=1,* delims==" %%A in ("%~dp0benchmark-settings-series-x.txt") do set "%%A=%%B"
if defined SCRIPTED for /f "usebackq eol=# tokens=1,* delims==" %%A in ("%~dp0benchmark-input-scripted.txt") do set "%%A=%%B"
set "VICTORY_CACHE_DIR=%~dp0cache-%PROFILE%"
set "VICTORY_PRESENT_TRACE_DIR=%~dp0frame-meter"
if not exist "%VICTORY_CACHE_DIR%" mkdir "%VICTORY_CACHE_DIR%"
if not exist "%~dp0frame-meter" mkdir "%~dp0frame-meter"
"%PROGRAM%" run "%~1" --execute --console %PROFILE%
exit /b %errorlevel%
