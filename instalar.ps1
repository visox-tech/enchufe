# Copia Enchufe a su carpeta, lo agrega al menu Inicio y lo pone a arrancar con Windows. Con -Quitar lo deshace.
param([switch]$Quitar)
$ErrorActionPreference = 'Stop'
$dir = "$env:LOCALAPPDATA\Programs\Enchufe"; $exe = "$dir\enchufe.exe"; $ico = "$dir\enchufe.ico"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'; $nombre = 'Enchufe'
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'Enchufe.lnk'
$nuevo = Join-Path $PSScriptRoot 'enchufe.exe'  # en la descarga
if (-not (Test-Path $nuevo)) { $nuevo = Join-Path $PSScriptRoot 'target\release\enchufe.exe' }  # al compilar

if (Get-Process enchufe -EA Ignore) {
    Start-Process $nuevo '--salir' -Wait
    for ($i = 0; $i -lt 50 -and (Get-Process enchufe -EA Ignore); $i++) { Start-Sleep -Milliseconds 100 }
}
if ($Quitar) {
    Remove-ItemProperty $run $nombre -EA Ignore
    $menu, $exe, $ico | Where-Object { Test-Path $_ } | Remove-Item
    'Enchufe desinstalado. Tus rutas siguen en %LOCALAPPDATA%\VisoxKit\Enchufe.'
    return
}
New-Item $dir -ItemType Directory -Force | Out-Null
Copy-Item $nuevo $exe -Force
if (Test-Path $ico) { Remove-Item $ico }  # hasta la 0.2.0 iba aparte; ahora va dentro del programa
$l = (New-Object -ComObject WScript.Shell).CreateShortcut($menu)
$l.TargetPath = $exe; $l.WorkingDirectory = $env:USERPROFILE; $l.IconLocation = "$exe,0"; $l.Description = 'Proyectos y puertos locales'
$l.Save()
Set-ItemProperty $run $nombre "`"$exe`" --inicio"
Start-Process $exe '--inicio' -WorkingDirectory $env:USERPROFILE
"Instalado en $exe"
