@ECHO OFF
PUSHD %~dp0\..
IF EXIST "Cargo.toml" GOTO Build
EXIT /B 1

:Build
cargo build --release
IF ERRORLEVEL 1 GOTO Failed
IF EXIST "dist" RD "dist" /S /Q
MD "dist"
FOR %%F IN ("target\release\*.exe") DO COPY "%%F" "dist\%%~nxF">NUL

ECHO Done! Press any key to exit . . .
PAUSE>NUL
EXIT /B 0

:Failed
ECHO Build failed! Press any key to exit . . .
PAUSE>NUL
EXIT /B 1
