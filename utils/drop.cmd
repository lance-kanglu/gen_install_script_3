@ECHO OFF
PUSHD %~dp0\..
IF EXIST "dist" GOTO Drop
EXIT /B 1

:Drop
FOR %%F IN ("dist\*.exe") DO SET "ProjectName=%%~nF"
IF "%ProjectName%" == "" EXIT /B 1
IF EXIST "%UserProfile%\Desktop\%ProjectName%" RD "%UserProfile%\Desktop\%ProjectName%" /S /Q
MD "%UserProfile%\Desktop\%ProjectName%"
WHERE 7ZA>NUL 2>NUL && GOTO DropContinue & GOTO NotFound

:DropContinue
PUSHD "dist"

:: Core part: 用本工具给自己生成安装脚本
7ZA a -t7z -mx5 "Setup.7z" "*"
"..\target\release\%ProjectName%.exe" programs-notop -zf ".\Setup.7z" -uzp "*" -pf "%ProjectName%" -psd "%ProjectName%"
IF ERRORLEVEL 1 GOTO GenFailed
POPD
MOVE "dist\Setup.7z" "%UserProfile%\Desktop\%ProjectName%"
MOVE "dist\Setup.ps1" "%UserProfile%\Desktop\%ProjectName%"
MOVE "dist\Setup.cmd" "%UserProfile%\Desktop\%ProjectName%"

ECHO Done! Press any key to exit . . .
PAUSE>NUL
PUSHD "%UserProfile%\Desktop\%ProjectName%"
START .
EXIT /B 0

:GenFailed
ECHO Generating 'Setup.ps1' and 'Setup.cmd' failed! Press any key to exit . . .
PAUSE>NUL
EXIT /B 1

:NotFound
ECHO Cannot find program '7za.exe' . . .
ECHO Press any key to exit . . .
PAUSE>NUL
EXIT /B 2
