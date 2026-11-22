; AeoliaNative.nsi -- side-by-side "Aeolia Native (Parallel)" NSIS installer.
; Issue #25 / ADR-0006 (unpacked NSIS, manual installer updates, parallel first).
;
; Compile-time defines supplied by build-installer.ps1 (all mandatory):
;   /DREV_FULL=<full git sha>   validated source revision
;   /DREV_SHORT=<short sha>     revision-stamped artifact name
;   /DSTAGE=<payload dir>       directory holding AeoliaNative.exe + VALIDATION.json
;   /DOUTFILE=<installer path>  revision-stamped output installer
;
; HARD GUARANTEES (do not weaken):
;   * Installs ONLY to $LOCALAPPDATA\Programs\AeoliaNativeParallel.
;   * Start Menu entry is named exactly "Aeolia Native (Parallel)".
;   * NO registry writes, NO file associations, NO protocols, NO app registration.
;   * NO AppxManifest / MSIX / Store / package identity of any kind.
;   * Does NOT uninstall, replace, upgrade, or otherwise touch the existing app.
;   * The bundled uninstaller removes ONLY the parallel copy and its shortcut.

!ifndef REV_FULL
  !error "REV_FULL is required: pass /DREV_FULL=<full git sha>"
!endif
!ifndef REV_SHORT
  !error "REV_SHORT is required: pass /DREV_SHORT=<short sha>"
!endif
!ifndef STAGE
  !error "STAGE is required: pass /DSTAGE=<payload directory>"
!endif
!ifndef OUTFILE
  !error "OUTFILE is required: pass /DOUTFILE=<installer output path>"
!endif

Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma

Name "Aeolia Native (Parallel)"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\AeoliaNativeParallel"

; Branding and PE version info identify the parallel copy and its exact revision.
BrandingText "Aeolia Native (Parallel) - ${REV_SHORT}"
VIProductVersion "0.1.0.0"
VIAddVersionKey "ProductName" "Aeolia Native (Parallel)"
VIAddVersionKey "FileDescription" "Side-by-side native Aeolia build (${REV_SHORT})"
VIAddVersionKey "CompanyName" "Aeolia"
VIAddVersionKey "LegalCopyright" "Aeolia"
VIAddVersionKey "FileVersion" "0.1.0.0"
VIAddVersionKey "ProductVersion" "0.1.0.0"

!define APP_EXE "AeoliaNative.exe"
!define SHORTCUT "$SMPROGRAMS\Aeolia Native (Parallel).lnk"

!include "MUI2.nsh"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

; Refuse a redirected install directory (e.g. /D=...) so this installer can
; never land on top of the existing application. MUI has no directory page,
; so the UI itself cannot change $INSTDIR; this blocks the command-line path.
Function .onInit
  StrCmp "$INSTDIR" "$LOCALAPPDATA\Programs\AeoliaNativeParallel" 0 wrong_dir
  Return
wrong_dir:
  MessageBox MB_ICONSTOP|MB_OK "This installer is locked to the isolated side-by-side folder:$\n$LOCALAPPDATA\Programs\AeoliaNativeParallel$\nRefusing to write to:$\n$INSTDIR"
  Abort
FunctionEnd

Section "Install parallel native build" SEC_PARALLEL
  SetOutPath "$INSTDIR"

  ; The validated release binary, renamed only for the parallel copy.
  File "/oname=${APP_EXE}" "${STAGE}\AeoliaNative.exe"
  ; In-payload markers: proves which source/binary this installer carries.
  File "${STAGE}\VALIDATION.json"

  ; Clearly named Start Menu entry. No AppUserModelID / registry / association
  ; is written, so the existing app's identity and taskbar grouping are intact.
  CreateShortcut "${SHORTCUT}" "$INSTDIR\${APP_EXE}"

  ; Removal path for the parallel copy only (never the existing app).
  WriteUninstaller "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Uninstall" SEC_UNINSTALL
  Delete "${SHORTCUT}"
  Delete "$INSTDIR\VALIDATION.json"
  Delete "$INSTDIR\Uninstall.exe"
  Delete "$INSTDIR\${APP_EXE}"
  RMDir "$INSTDIR"
SectionEnd
