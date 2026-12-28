@echo off
setlocal
rem Trust-minimizing first run. Select a local test copy with File > Open.
set "RUSTUDIO_NO_STUDIO_FETCH=1"
set "RUSTUDIO_NO_PLUGINS=1"
set "RUSTUDIO_NO_ADDONS=1"
set "RUSTUDIO_NO_UPDATE_CHECK=1"
set "RUSTUDIO_MCP="
set "RUSTUDIO_LOCAL_AGENT_ONLY=1"
set "RUSTUDIO_CACHE_DIR=%~dp0cache"
start "" /D "%~dp0" "%~dp0rustudio.exe" --no-plugins --no-addons
endlocal
