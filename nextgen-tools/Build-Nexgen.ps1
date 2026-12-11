[CmdletBinding()]
param([ValidateSet('Release','Tracy','Both')][string]$Mode='Both',[string]$OutputRoot,[ValidateSet('thin','fat')][string]$Lto='thin',[ValidateRange(1,12)][int]$Jobs=4)
$ErrorActionPreference='Stop'
$repo=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not $OutputRoot) {$OutputRoot=Join-Path $repo 'nextgen-build'}
$OutputRoot=[IO.Path]::GetFullPath($OutputRoot)
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {throw 'Install Rust via rustup first.'}
function Find-Dxc {
    if ($env:DXC) {
        $command = Get-Command -Name $env:DXC -CommandType Application -ErrorAction SilentlyContinue |
            Select-Object -First 1
        if (-not $command) { throw "DXC points to '$env:DXC', which could not be found." }
        return $command.Source
    }

    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    foreach ($root in @($kits, 'C:\VulkanSDK')) {
        $relativeDxc = if ($root -eq $kits) { 'x64\dxc.exe' } else { 'Bin\dxc.exe' }
        $versions = Get-ChildItem -LiteralPath $root -Directory -ErrorAction SilentlyContinue |
            Where-Object Name -Match '^\d+\.\d+(\.\d+){0,2}$' |
            Sort-Object { [version]$_.Name } -Descending
        foreach ($version in $versions) {
            $candidate = Join-Path $version.FullName $relativeDxc
            if (Test-Path -LiteralPath $candidate -PathType Leaf) { return $candidate }
        }
    }

    $command = Get-Command -Name dxc.exe -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if ($command) { return $command.Source }
    throw 'DXC could not be found. Install the Windows or Vulkan SDK, or set DXC to dxc.exe.'
}
$names=@('DXC','CARGO_TARGET_DIR','RUSTFLAGS','CARGO_ENCODED_RUSTFLAGS','CARGO_PROFILE_RELEASE_LTO','CARGO_PROFILE_RELEASE_CODEGEN_UNITS')
$previous=@{}; foreach($n in $names){$previous[$n]=[Environment]::GetEnvironmentVariable($n,'Process')}
Push-Location -LiteralPath $repo
try {
  & cargo --version
  if($LASTEXITCODE -ne 0){throw 'Cargo unavailable for pinned toolchain.'}
  $env:DXC=Find-Dxc
  & $env:DXC -help | Out-Null
  if($LASTEXITCODE -ne 0){throw 'DXC failed to start.'}
  $env:RUSTFLAGS='-C target-cpu=x86-64-v3'
  Remove-Item Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction SilentlyContinue
  $env:CARGO_PROFILE_RELEASE_LTO=$Lto
  if($Lto -eq 'fat'){$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS='1'}else{Remove-Item Env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS -ErrorAction SilentlyContinue}
  $modes=if($Mode -eq 'Both'){@('Release','Tracy')}else{@($Mode)}
  foreach($m in $modes){
    $env:CARGO_TARGET_DIR=Join-Path $OutputRoot $m
    $argsBuild=@('build','--release','--locked','--jobs',"$Jobs",'-p','larp','--target','x86_64-pc-windows-msvc')
    if($m -eq 'Tracy'){$argsBuild+=@('--features','tracy')}
    & cargo @argsBuild
    if($LASTEXITCODE -ne 0){throw "Build failed: $m"}
    $exe=Join-Path $env:CARGO_TARGET_DIR 'x86_64-pc-windows-msvc/release/vodka.exe'
    if(-not (Test-Path -LiteralPath $exe -PathType Leaf)){throw "Missing executable: $exe"}
    Get-FileHash -LiteralPath $exe -Algorithm SHA256 | Format-List
  }
} finally {
  Pop-Location
  foreach($n in $names){[Environment]::SetEnvironmentVariable($n,$previous[$n],'Process')}
}
