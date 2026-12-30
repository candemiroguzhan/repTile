$ErrorActionPreference='Stop'
$hashes=@{
 'maxrev.gdal.core'='17E1CF74B5759B688B28EA40F40EA0E3457275D50CF623A78DDB2EE2C9C6E667'
 'maxrev.gdal.windowsruntime.minimal'='76AA04088928ADCB6EE9E2E42E16D3329EEF136394D470B12245D981666C13BA'
}
foreach($id in $hashes.Keys){
 $v='3.13.4.708'
 curl.exe -fLsS "https://api.nuget.org/v3-flatcontainer/$id/$v/$id.$v.nupkg" -o "native/$id.zip"
 if($LASTEXITCODE){throw "Download failed for $id"}
 if((Get-FileHash "native/$id.zip").Hash -ne $hashes[$id]){throw "Archive mismatch for $id"}
 tar.exe -xf "native/$id.zip" -C native
 if($LASTEXITCODE){throw "Extraction failed for $id"}
}