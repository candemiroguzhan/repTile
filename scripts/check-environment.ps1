$ErrorActionPreference='Continue'
rustup show
rustc -V
cargo -V
node -v
npm.cmd -v
Get-Command gdalinfo,proj -ErrorAction SilentlyContinue
Get-ChildItem 'C:\Program Files (x86)\Microsoft\EdgeWebView\Application' -Name
& "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
Get-ChildItem "$PSScriptRoot/../native/runtimes/win-x64/native" -Filter '*.dll' | Where-Object Name -Match 'gdal|proj' | Select-Object FullName
Get-ChildItem Env: | Where-Object Name -Match 'GDAL|PROJ'