$previousPreference=$ErrorActionPreference
$ErrorActionPreference='Stop'
Set-Location "$PSScriptRoot\.."
if(!(Test-Path native)){New-Item -ItemType Directory native}
$bin=(Join-Path $pwd 'native\runtimes\win-x64\native')
if(!(Test-Path "$bin\gdal.dll")){ & "$PSScriptRoot\download.ps1" }
$vs=& "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -latest -property installationPath
$tools=(Get-ChildItem "$vs\VC\Tools\MSVC\*\bin\Hostx64\x64" | Sort-Object FullName -Descending | Select-Object -First 1).FullName
$env:Path="$bin;$tools;$env:Path"
$env:PROJ_DATA="$bin\maxrev.gdal.core.libshared"
$env:GDAL_DATA="$pwd\native\runtimes\any\native\gdal-data"
if(!(Test-Path "$bin\gdal_i.lib")){
@('LIBRARY gdal.dll','EXPORTS') + @(& "$tools\dumpbin.exe" /exports "$bin\gdal.dll" | ForEach-Object {if($_ -match '^\s+\d+\s+\w+\s+\w+\s+(\w+)$'){$Matches[1]}}) | Set-Content native/gdal.def -Encoding ascii
& "$tools\lib.exe" /def:native/gdal.def /machine:x64 "/out:$bin\gdal_i.lib"
if($LASTEXITCODE){throw 'Cannot create GDAL import library'}
Copy-Item "$bin\gdal_i.lib" "$bin\gdal.lib"
}
[IO.Directory]::CreateDirectory((Join-Path $pwd 'native/package'))|Out-Null
$ErrorActionPreference=$previousPreference
