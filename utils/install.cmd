@ECHO OFF
PUSHD "%~dp0"
ECHO Invoking 'build.cmd' . . .
CALL ".\build.cmd"

ECHO.
ECHO Invoking 'drop.cmd' . . .
CALL ".\drop.cmd"

FOR %%F IN ("%~dp0..\dist\*.exe") DO SET "ProjectName=%%~nF"
ECHO.
ECHO Running '%UserProfile%\Desktop\%ProjectName%\Setup.ps1' . . .
START "" POWERSHELL -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%UserProfile%\Desktop\%ProjectName%\Setup.ps1"

ECHO Done! You should see a new PowerShell window . . .
PING -n 2 localhost>NUL
EXIT /B 0
