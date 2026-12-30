param([Parameter(Mandatory)][string]$Raster,[int]$MinZoom=8,[int]$MaxZoom=10,[int[]]$Workers=@(1,2,4,8,16,32),[int[]]$Metatiles=@(1,2,4,8),[string]$Output='native/benchmarks',[switch]$Reference)
. "$PSScriptRoot/setup-dev.ps1"
$ErrorActionPreference='Continue'
$Raster=(Resolve-Path -LiteralPath $Raster).Path
$root=New-Item -ItemType Directory -Path (Join-Path $Output ([guid]::NewGuid().ToString()))
$rows=@()
function Invoke-TileMeasurement($engine,$threads,$meta,$pass){
 $out=Join-Path $root.FullName "$engine-$threads-$meta-$pass"
 $exe="$pwd/target/release/reptile.exe"
 $arguments=@('tile','--input',('"' + $Raster + '"'),'--output',('"'+$out+'"'),'--format','png','--min-zoom',$MinZoom,'--max-zoom',$MaxZoom,'--threads',$threads,'--metatile',$meta,'--memory-limit',8192,'--resampling','bilinear')
 if($engine -eq 'gdal'){
 $exe=(Get-Command gdal.exe -ErrorAction Stop).Source
 $arguments=@('raster','tile','--min-zoom',$MinZoom,'--max-zoom',$MaxZoom,'--num-threads',$threads,'--resampling','bilinear','--output-format','PNG',('"'+$Raster+'"'),('"'+$out+'"'))
 }
 $timer=[Diagnostics.Stopwatch]::StartNew()
 $process=Start-Process -WindowStyle Hidden -FilePath $exe -ArgumentList $arguments -PassThru -RedirectStandardError "$out.log" -RedirectStandardOutput "$out.txt"
 $handle=$process.Handle
 $peak=0
 while(!$process.WaitForExit(10)){ $process.Refresh(); $peak=[math]::Max([long]$peak,[long]$process.PeakWorkingSet64) }
 $timer.Stop()
 if($process.ExitCode -ne 0){throw "See $out.log"}
 $tiles=Get-ChildItem $out -Filter '*.png' -Recurse | Measure-Object Length -Sum
 $elapsed=$timer.Elapsed.TotalSeconds
 [pscustomobject]@{engine=$engine;source=$Raster;minZoom=$MinZoom;maxZoom=$MaxZoom;threads=$threads;metatile=$meta;pass=$pass;seconds=$elapsed;tiles=$tiles.Count;tilesPerSecond=$tiles.Count/$elapsed;bytes=$tiles.Sum;peakBytes=$peak;cpuPercent=$process.TotalProcessorTime.TotalSeconds*100/$elapsed/[Environment]::ProcessorCount}
}
foreach($w in $Workers){
 if($w -gt [Environment]::ProcessorCount){continue}
 foreach($m in $Metatiles){
 foreach($pass in 'first','warm'){
 $rows+=Invoke-TileMeasurement 'repTile' $w $m $pass
 if($Reference -and $m -eq 1){$rows+=Invoke-TileMeasurement 'gdal' $w 1 $pass}
 $rows | ConvertTo-Json | Set-Content "$root/results.json" -Encoding UTF8
 $rows | Export-Csv "$root/results.csv" -NoTypeInformation -Encoding UTF8
 }}}
$rows | Format-Table engine,threads,metatile,pass,tiles,tilesPerSecond,peakBytes
Write-Output $root.FullName