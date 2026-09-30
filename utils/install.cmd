@ECHO OFF
PUSHD "%~dp0"
ECHO Invoking 'build.cmd' . . .
CALL ".\build.cmd"

POPD
ECHO.
ECHO Invoking 'drop.cmd' . . .
CALL ".\drop.cmd"

FOR %%F IN ("%~dp0..\dist\*.exe") DO SET "ProjectName=%%~nF"
ECHO.
ECHO Running '%UserProfile%\Desktop\%ProjectName%\Setup.cmd' . . .
START "" CMD /C "%UserProfile%\Desktop\%ProjectName%\Setup.cmd"

ECHO Done! You should see a new console window . . .
PING -n 2 localhost>NUL
EXIT /B 0
