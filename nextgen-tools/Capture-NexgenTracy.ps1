[CmdletBinding()]
param([Parameter(Mandatory)][string]$CaptureExe,[Parameter(Mandatory)][string]$Output,[ValidateRange(1,65535)][int]$Port=8086)
$ErrorActionPreference='Stop'
$exe=(Resolve-Path -LiteralPath $CaptureExe).Path
if([IO.Path]::GetFileName($exe) -ne 'tracy-capture.exe'){throw 'Select the trusted Tracy capture executable matching the engine client.'}
$out=[IO.Path]::GetFullPath($Output)
if(Test-Path -LiteralPath $out){throw 'Capture already exists.'}
if(-not (Test-Path -LiteralPath (Split-Path -Parent $out) -PathType Container)){throw 'Create output directory first.'}
Write-Host 'Start the Tracy build separately. Stop capture using the capture utility controls. Release builds do not expose Tracy.'
& $exe -a 127.0.0.1 -p $Port -o $out
if($LASTEXITCODE -ne 0){throw "Tracy capture failed: $LASTEXITCODE"}
if(-not (Test-Path -LiteralPath $out -PathType Leaf)){throw 'No capture generated.'}
Get-FileHash -LiteralPath $out -Algorithm SHA256
