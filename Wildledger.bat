@echo off
cd /d "%~dp0"
py -3 -m wildledger
if errorlevel 1 pause
