; Tauri NSIS 安装钩子：在 Windows 7/8/8.1 上安装兼容的 WebView2 109，
; 在 Windows 10/11 上沿用在线 Bootstrapper（系统通常已自带 WebView2）。
;
; 背景：Microsoft Edge WebView2 110 及以上版本不再支持 Windows 7/8/8.1，
; 自动下载最新 Evergreen 运行时会以 0x8007007F（-2147024769）等错误失败。
; 因此 tauri.conf.json 将 webviewInstallMode 设为 skip，由本钩子接管：
; - Windows 10+：下载并运行官方 Bootstrapper（自动获取最新版）；
; - Windows 7/8/8.1：安装随构建内嵌的 109.0.1518.78 独立离线安装包。

!include "LogicLib.nsh"
!include "WinVer.nsh"

!define WEBVIEW2_APP_GUID "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!define WEBVIEW2_BOOTSTRAPPER_URL "https://go.microsoft.com/fwlink/p/?LinkId=2124703"
!define WEBVIEW2_WIN7_X64_INSTALLER "MicrosoftEdgeWebView2RuntimeInstallerX64_109.0.1518.78.exe"

; 宏体展开在生成的安装脚本中，${__FILEDIR__} 会指向生成脚本目录；
; 在顶层先记录下来，才能引用与 hooks.nsh 同目录的安装包。
!define MVIEW_HOOK_DIR "${__FILEDIR__}"

Var MviewWebView2Version
Var MviewWebView2DownloadResult
Var MviewWebView2InstallerPath
Var MviewWebView2ExitCode

!macro MVIEW_INSTALL_WEBVIEW2
  ; 与 Tauri 默认 webview2.nsh 相同的检测逻辑，同时兼容 64 位、32 位与当前用户安装。
  StrCpy $MviewWebView2Version ""
  ${If} ${RunningX64}
    ReadRegStr $MviewWebView2Version HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_APP_GUID}" "pv"
  ${Else}
    ReadRegStr $MviewWebView2Version HKLM "SOFTWARE\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_APP_GUID}" "pv"
  ${EndIf}
  ${If} $MviewWebView2Version == ""
    ReadRegStr $MviewWebView2Version HKCU "SOFTWARE\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_APP_GUID}" "pv"
  ${EndIf}

  ${If} $MviewWebView2Version != ""
    DetailPrint "WebView2 Runtime $MviewWebView2Version is already installed."
  ${Else}
    InitPluginsDir
    ${If} ${AtLeastWin10}
      DetailPrint "Downloading the WebView2 Runtime bootstrapper..."
      NSISdl::download "${WEBVIEW2_BOOTSTRAPPER_URL}" "$PLUGINSDIR\MicrosoftEdgeWebview2Setup.exe"
      Pop $MviewWebView2DownloadResult
      ${If} $MviewWebView2DownloadResult != "success"
        DetailPrint "WebView2 bootstrapper download failed: $MviewWebView2DownloadResult"
        MessageBox MB_ICONSTOP "Failed to download the WebView2 Runtime bootstrapper ($MviewWebView2DownloadResult). Please check your network connection and run the installer again."
        Abort "WebView2 bootstrapper download failed: $MviewWebView2DownloadResult"
      ${EndIf}
      StrCpy $MviewWebView2InstallerPath "$PLUGINSDIR\MicrosoftEdgeWebview2Setup.exe"
    ${Else}
      ; Windows 7/8/8.1 最后可用的 Evergreen 版本为 109.0.1518.78。
      DetailPrint "Installing the WebView2 Runtime 109.0.1518.78 for Windows 7/8/8.1..."
      File "/oname=$PLUGINSDIR\${WEBVIEW2_WIN7_X64_INSTALLER}" "${MVIEW_HOOK_DIR}\${WEBVIEW2_WIN7_X64_INSTALLER}"
      StrCpy $MviewWebView2InstallerPath "$PLUGINSDIR\${WEBVIEW2_WIN7_X64_INSTALLER}"
    ${EndIf}

    DetailPrint "Running the WebView2 Runtime installer..."
    ExecWait '"$MviewWebView2InstallerPath" /silent /install' $MviewWebView2ExitCode
    ${If} $MviewWebView2ExitCode != 0
      DetailPrint "WebView2 Runtime installer exited with code $MviewWebView2ExitCode"
      MessageBox MB_ICONSTOP "Failed to install the WebView2 Runtime (exit code $MviewWebView2ExitCode).$\r$\n$\r$\nOn Windows 7, install updates KB2533623 and KB3063858 (and Service Pack 1) first, then run this installer again. Error -2147024769 (0x8007007F) usually means one of these updates is missing."
      Abort "WebView2 Runtime installation failed: $MviewWebView2ExitCode"
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro MVIEW_INSTALL_WEBVIEW2
!macroend
