# Tiny GUI helper for preparing the programs (runs in the console session via start-interactive.ps1).
# Usage: ui.ps1 (reads C:\bench\results\ui.actions) or ui.ps1 "click 828 392; key {ENTER}; type N0CALL; wait 2; shot name"
param([string]$Actions)
if (-not $Actions) { $Actions = Get-Content -Raw C:\bench\results\ui.actions }
Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class U { [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint f,uint x,uint y,uint d,UIntPtr e); }
"@
foreach ($a in $Actions -split ';') {
  $w = $a.Trim() -split ' ', 2; $arg = if ($w.Count -gt 1) { $w[1] } else { "" }
  switch ($w[0]) {
    "click"  { $x,$y = $arg -split ' '; [U]::SetCursorPos([int]$x-3,[int]$y-3); Start-Sleep -m 150; [U]::SetCursorPos([int]$x,[int]$y); Start-Sleep -m 250; [U]::mouse_event(2,0,0,0,[UIntPtr]::Zero); [U]::mouse_event(4,0,0,0,[UIntPtr]::Zero); Start-Sleep -m 400 }
    "dclick" { $x,$y = $arg -split ' '; [U]::SetCursorPos([int]$x,[int]$y); 1..2 | % { [U]::mouse_event(2,0,0,0,[UIntPtr]::Zero); [U]::mouse_event(4,0,0,0,[UIntPtr]::Zero) }; Start-Sleep -m 400 }
    "wheel"  { $x,$y,$n = $arg -split ' '; [U]::SetCursorPos([int]$x,[int]$y); 1..[int]$n | % { [U]::mouse_event(0x800,0,0,[uint32]4294967176,[UIntPtr]::Zero); Start-Sleep -m 30 }; Start-Sleep -m 300 }
    "key"    { [System.Windows.Forms.SendKeys]::SendWait($arg); Start-Sleep -m 300 }
    "type"   { [System.Windows.Forms.SendKeys]::SendWait($arg); Start-Sleep -m 300 }
    "wait"   { Start-Sleep -s ([int]$arg) }
    "shot"   { & C:\bench\shot.ps1 $arg }
    "" { }
    default  { "unknown action $($w[0])" }
  }
}
New-Item -Force C:\bench\results\ui.done | Out-Null
