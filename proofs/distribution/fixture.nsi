Unicode true
RequestExecutionLevel user
SilentInstall silent
SilentUnInstall silent
Name "Bladesurge test fixture"
OutFile "proof-package.exe"
InstallDir "$EXEDIR\Installed app"
Section
  SetOutPath "$INSTDIR"
  File "/oname=fixture.exe" "old.exe"
  WriteUninstaller "$INSTDIR\remove.exe"
SectionEnd
Section "Uninstall"
  Delete "$INSTDIR\fixture.exe"
  Delete "$INSTDIR\remove.exe"
  RMDir "$INSTDIR"
SectionEnd
