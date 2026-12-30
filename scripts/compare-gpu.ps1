param(
 [Parameter(Mandatory=$true)][string]$InputPath,
 [Parameter(Mandatory=$true)][int]$Epsg,
 [Parameter(Mandatory=$true)][int]$Zoom,
 [int]$Threads=0,
 [int]$Rounds=3
)
$ErrorActionPreference='Stop'
$exe=Join-Path $PSScriptRoot '../target/release/reptile.exe'
$root=Join-Path $PWD ("gpu-comparison-"+[guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $root | Out-Null
$rows=foreach($round in 1..$Rounds){
 $order=if($round%2){'cpu','gpu'}else{'gpu','cpu'}
 foreach($mode in $order){
 $dir=Join-Path $root "$round-$mode"
 $opts=@('tile','--input',$InputPath,'--output',$dir,'--format','webp','--output-epsg',$Epsg,'--min-zoom',$Zoom,'--max-zoom',$Zoom,'--threads',$Threads,'--metatile',2,'--resampling','bilinear')
 if($mode -eq 'gpu'){$opts+='--gpu'}
 $watch=[Diagnostics.Stopwatch]::StartNew()
 $ErrorActionPreference='Continue'
 & $exe @opts 2> (Join-Path $root "$round-$mode.log") | Out-Null
 $watch.Stop()
 $ErrorActionPreference='Stop'
 if($LASTEXITCODE){throw "Check $root/$round-$mode.log"}
 $p=Get-Content -LiteralPath (Join-Path $dir 'processing-report.json') -Raw | ConvertFrom-Json
 [pscustomobject]@{Round=$round;Mode=$mode;Workers=$p.workers;GPU=$p.gpuDevice;GpuMetatiles=$p.gpuMetatiles;Written=$p.generated;Skipped=$p.skipped;Seconds=$p.elapsed;WallSeconds=$watch.Elapsed.TotalSeconds}
 }
}
$rows | Export-Csv -NoTypeInformation -Path (Join-Path $root 'comparison.csv')
$rows
Write-Host $root