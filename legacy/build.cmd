@echo off
taskkill /im NightVis.exe /im Raven.exe /f >nul 2>&1
if not exist "%~dp0bin" mkdir "%~dp0bin"
del /q "%~dp0bin\*.dll" >nul 2>&1
%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe /nologo /nowarn:649 /target:winexe /platform:x64 /optimize /out:"%~dp0bin\Raven.exe" ^
  /r:System.Web.Extensions.dll /r:"%~dp0lib\Microsoft.Web.WebView2.Core.dll" /r:"%~dp0lib\Microsoft.Web.WebView2.WinForms.dll" ^
  /resource:"%~dp0ui.html",ui.html ^
  /resource:"%~dp0lib\Microsoft.Web.WebView2.Core.dll",Microsoft.Web.WebView2.Core.dll ^
  /resource:"%~dp0lib\Microsoft.Web.WebView2.WinForms.dll",Microsoft.Web.WebView2.WinForms.dll ^
  /resource:"%~dp0lib\WebView2Loader.dll",WebView2Loader.dll ^
  "%~dp0Raven.cs"
