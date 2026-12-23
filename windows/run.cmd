@echo off
rem run <command>: runs it with the app's own Git, Node and pnpm. The app sets the same things itself
rem (src/os.rs); this is for the commands it gives people to paste into PowerShell.
setlocal
set "PATH=%~dp0pnpm;%~dp0node;%~dp0git\cmd;%~dp0git\usr\bin;%PATH%"
set "GIT_CONFIG_SYSTEM=%~dp0gitconfig"
%*
