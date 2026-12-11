[CmdletBinding()]
param([Parameter(Mandatory)][int]$ProcessId,[ValidateRange(1,3600)][int]$Seconds=120,[ValidateRange(1,60)][int]$Interval=2,[string]$OutputRoot=(Join-Path $PSScriptRoot 'captures'))
$ErrorActionPreference='Stop'
$p=Get-Process -Id $ProcessId
$start=$p.StartTime
$folder=Join-Path $OutputRoot ((Get-Date -Format 'yyyyMMdd-HHmmss')+'-'+$ProcessId+'-'+[guid]::NewGuid().ToString('N').Substring(0,8))
New-Item -ItemType Directory -Path $folder -Force | Out-Null
$exe=$p.Path
$hash=if($exe -and (Test-Path -LiteralPath $exe)){(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash}else{$null}
[pscustomobject]@{pid=$ProcessId; executable=$exe; sha256=$hash; started=$start.ToUniversalTime().ToString('o'); logicalProcessors=[Environment]::ProcessorCount; intervalSeconds=$Interval; durationRequested=$Seconds}|ConvertTo-Json|Set-Content -LiteralPath (Join-Path $folder 'session.json') -Encoding UTF8
$nv=Get-Command nvidia-smi -ErrorAction SilentlyContinue
$clock=[Diagnostics.Stopwatch]::StartNew(); $lastTime=0.0; $lastCpu=$p.CPU
while($clock.Elapsed.TotalSeconds -lt $Seconds){
  Start-Sleep -Seconds $Interval
  $p=Get-Process -Id $ProcessId -ErrorAction SilentlyContinue
  if(-not $p -or $p.StartTime -ne $start){break}
  $t=$clock.Elapsed.TotalSeconds; $cpu=$p.CPU
  $os=Get-CimInstance Win32_OperatingSystem -ErrorAction SilentlyContinue
  $stamp=[DateTime]::UtcNow.ToString('o')
  [pscustomobject]@{utc=$stamp; elapsedSeconds=[math]::Round($t,3); cpuPercent=[math]::Round(100*($cpu-$lastCpu)/([Environment]::ProcessorCount*($t-$lastTime)),2); workingSetMiB=[math]::Round($p.WorkingSet64/1MB,2); privateMiB=[math]::Round($p.PrivateMemorySize64/1MB,2); threads=$p.Threads.Count; freeRamMiB=if($os){[math]::Round($os.FreePhysicalMemory/1024,2)}else{$null}}|Export-Csv -LiteralPath (Join-Path $folder 'process.csv') -NoTypeInformation -Append -Encoding UTF8
  $lastTime=$t; $lastCpu=$cpu
  if($nv){
    & $nv.Source '--query-gpu=index,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw,clocks.gr' '--format=csv,noheader,nounits' 2>> (Join-Path $folder 'nvidia-errors.txt') | ForEach-Object { "$stamp,$_" } | Add-Content -LiteralPath (Join-Path $folder 'nvidia.csv') -Encoding UTF8
  }
}
'utc,index,gpuPercent,vramUsedMiB,vramTotalMiB,tempC,powerW,graphicsClockMHz'|Set-Content -LiteralPath (Join-Path $folder 'nvidia-columns.txt') -Encoding UTF8
Write-Output $folder
