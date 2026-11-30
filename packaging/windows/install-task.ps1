# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Registers HyWarp as a scheduled task that starts at boot, for this folder
# and the user running this script, without that user signing in. Run it
# from an elevated PowerShell in the installation folder:
#
#   .\install-task.ps1              register and start
#   .\install-task.ps1 -Uninstall   stop and remove
#   .\install-task.ps1 -Print       only print what it would register
#
# Stop the background copy first (.\hywarp.exe service stop): the task runs
# the server itself, in the foreground, with its output in logs\hywarp.log.
# Registering also limits the folder's access to that user, SYSTEM and
# Administrators, since .env holds secrets.
param(
  [switch]$Uninstall,
  [switch]$Print,
  [string]$User = "$env:USERDOMAIN\$env:USERNAME"
)
$ErrorActionPreference = 'Stop'

$name = 'HyWarp'
$dir = $PSScriptRoot
$exe = Join-Path $dir 'hywarp.exe'
$log = Join-Path $dir 'logs\hywarp.log'
$command = "/d /s /c `"`"$exe`" start >> `"$log`" 2>&1`""

if ($Print) {
  "Task:    $name, at startup, whether or not $User is signed in"
  "Runs:    cmd.exe $command"
  "As:      $User, not elevated"
  exit 0
}

$admin = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $admin.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
  Write-Error 'Run it from an elevated PowerShell (Run as administrator).'
}

if ($Uninstall) {
  & $exe service stop
  Unregister-ScheduledTask -TaskName $name -Confirm:$false -ErrorAction SilentlyContinue
  "$name is stopped and removed"
  exit 0
}

New-Item -ItemType Directory -Force (Join-Path $dir 'logs') | Out-Null
# The user, SYSTEM and Administrators only, inherited by everything inside.
icacls $dir /inheritance:r /grant:r "${User}:(OI)(CI)F" '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F' /Q
if ($LASTEXITCODE -ne 0) { Write-Error "icacls failed for $dir" }

$action = New-ScheduledTaskAction -Execute 'cmd.exe' -Argument $command -WorkingDirectory $dir
$trigger = New-ScheduledTaskTrigger -AtStartup
# S4U: runs without a stored password and without the user signed in.
$principal = New-ScheduledTaskPrincipal -UserId $User -LogonType S4U -RunLevel Limited
$settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) `
  -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew `
  -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable
Register-ScheduledTask -TaskName $name -Action $action -Trigger $trigger -Principal $principal `
  -Settings $settings -Force | Out-Null
Start-ScheduledTask -TaskName $name
"$name is registered and started: Get-ScheduledTask $name, .\hywarp.exe service log"
