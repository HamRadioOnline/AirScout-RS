# Runs a PowerShell script in the console session of the logged-on user `bench` (GUI programs
# started from an SSH session cannot show windows). Returns at once; output goes to -Log.
# Refuses (exit 1) while a task of the same name is still running.
param([Parameter(Mandatory)][string]$Script, [string]$ScriptArgs = "", [string]$Log = "C:\bench\results\interactive.log", [string]$Name = "bench-interactive")
$ErrorActionPreference = "Stop"
$old = Get-ScheduledTask -TaskName $Name -ErrorAction SilentlyContinue
if ($old -and $old.State -eq "Running") {
    Write-Output "refused: task $Name is already running; nothing started"
    exit 1
}
New-Item -ItemType Directory -Force (Split-Path $Log) | Out-Null
$arg = "-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -Command `"& '$Script' $ScriptArgs *>&1 | Out-File -Encoding utf8 '$Log'`""
$a = New-ScheduledTaskAction -Execute powershell.exe -Argument $arg
$p = New-ScheduledTaskPrincipal -UserId "$env:COMPUTERNAME\bench" -LogonType Interactive -RunLevel Highest
$s = New-ScheduledTaskSettingsSet -ExecutionTimeLimit (New-TimeSpan -Hours 48) -AllowStartIfOnBatteries
Register-ScheduledTask -TaskName $Name -Action $a -Principal $p -Settings $s -Force | Out-Null
$t0 = Get-Date
Start-ScheduledTask $Name
# report "started" only once the task is running or has run since $t0
for ($i = 0; $i -lt 20; $i++) {
    $state = (Get-ScheduledTask -TaskName $Name).State
    $info = Get-ScheduledTaskInfo -TaskName $Name
    if ($state -eq "Running" -or $info.LastRunTime -ge $t0.AddSeconds(-1)) { Write-Output "started $Name"; exit 0 }
    Start-Sleep -Milliseconds 500
}
Write-Output "not started: task $Name did not run within 10 s (state $state)"
exit 1
