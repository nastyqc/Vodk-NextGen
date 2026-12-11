[CmdletBinding()]
param([ValidateSet('Release','Tracy')][string]$Mode='Release',[Parameter(Mandatory)][string]$Destination,[string]$BuildRoot,[switch]$DownloadRuntimes)
$ErrorActionPreference='Stop'
$repo=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if(-not $BuildRoot){$BuildRoot=Join-Path $repo 'nextgen-build'}
$exe=Join-Path $BuildRoot "$Mode/x86_64-pc-windows-msvc/release/vodka.exe"
if(-not (Test-Path -LiteralPath $exe -PathType Leaf)){throw 'Compile the selected mode first.'}
$dest=[IO.Path]::GetFullPath($Destination)
if(Test-Path -LiteralPath $dest){throw 'Destination already exists; choose a new directory.'}
$source=Join-Path $repo 'shaders/replace'; $compiled=Join-Path $repo 'target/shader-replace'
$includes=@(Get-ChildItem (Join-Path $repo 'shaders') -File -Recurse | Where-Object Extension -In '.hlsli','.h')
$files=@(Get-ChildItem -LiteralPath $source -File | Where-Object Extension -In '.hlsl','.views','.interface')
if(-not ($files | Where-Object Extension -EQ '.hlsl')){throw 'No shader sources.'}
$verified=@(foreach($f in $files){
  $name=if($f.Extension -eq '.hlsl'){[IO.Path]::ChangeExtension($f.Name,'.dxil')}else{$f.Name}
  $out=Get-Item -LiteralPath (Join-Path $compiled $name)
  if($f.Extension -eq '.hlsl'){
    if($out.Length -lt 32 -or $out.LastWriteTimeUtc -lt $f.LastWriteTimeUtc -or @($includes | Where-Object LastWriteTimeUtc -GT $out.LastWriteTimeUtc).Count -gt 0){throw "Stale shader: $name"}
  }elseif((Get-FileHash $out.FullName).Hash -ne (Get-FileHash $f.FullName).Hash){throw "Metadata mismatch: $name"}
  $out
})
New-Item -ItemType Directory -Path $dest | Out-Null
foreach($folder in @('scripts','shader-replace','licenses')){New-Item -ItemType Directory -Path (Join-Path $dest $folder)|Out-Null}
Copy-Item -LiteralPath $exe -Destination (Join-Path $dest 'vodka.exe')
foreach($name in @('LICENSE','README.md','CHANGELOG.md','scripts/get-runtimes.ps1')){Copy-Item -LiteralPath (Join-Path $repo $name) -Destination (Join-Path $dest $name)}
$licenses=@{'D3D12MA-LICENSE.txt'='crates/larp-gpu/d3d12ma/LICENSE.txt';'D3D12MA-NOTICES.txt'='crates/larp-gpu/d3d12ma/NOTICES.txt';'VI-Ultrawide-CREDITS.txt'='crates/larp-ultrawide/CREDITS.txt'}
foreach($name in $licenses.Keys){Copy-Item -LiteralPath (Join-Path $repo $licenses[$name]) -Destination (Join-Path $dest "licenses/$name")}
foreach($f in $verified){Copy-Item -LiteralPath $f.FullName -Destination (Join-Path $dest 'shader-replace')}
if($DownloadRuntimes){& (Join-Path $dest 'scripts/get-runtimes.ps1') -Destination $dest -Components D3D12,DLSS,DLSSRR,Streamline,FSR,XeSS,SDL3}
Get-ChildItem -LiteralPath $dest -Recurse -File | ForEach-Object { '{0}  {1}' -f (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash,$_.FullName.Substring($dest.Length).TrimStart('\','/') } | Set-Content -LiteralPath (Join-Path $dest 'SHA256SUMS.txt') -Encoding ASCII
Write-Host "Engine-only package: $dest. Runtime download requested: $DownloadRuntimes. No launcher or game files included."
