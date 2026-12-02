# Set the primary display resolution (console session). Usage: setres.ps1 1920 1080
param([int]$W = 1920, [int]$H = 1080)
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class D {
 [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Ansi)] public struct DEVMODE {
  [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string dmDeviceName; public short dmSpecVersion, dmDriverVersion, dmSize, dmDriverExtra; public int dmFields;
  public int dmPositionX, dmPositionY, dmDisplayOrientation, dmDisplayFixedOutput; public short dmColor, dmDuplex, dmYResolution, dmTTOption, dmCollate;
  [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string dmFormName; public short dmLogPixels; public int dmBitsPerPel, dmPelsWidth, dmPelsHeight, dmDisplayFlags, dmDisplayFrequency, dmICMMethod, dmICMIntent, dmMediaType, dmDitherType, dmReserved1, dmReserved2, dmPanningWidth, dmPanningHeight; }
 [DllImport("user32.dll")] public static extern bool EnumDisplaySettings(string n, int m, ref DEVMODE d);
 [DllImport("user32.dll")] public static extern int ChangeDisplaySettings(ref DEVMODE d, int f);
}
"@
$d = New-Object D+DEVMODE; $d.dmSize = [Runtime.InteropServices.Marshal]::SizeOf($d)
[void][D]::EnumDisplaySettings($null, -1, [ref]$d)
$d.dmPelsWidth = $W; $d.dmPelsHeight = $H; $d.dmFields = 0x80000 -bor 0x100000
"ChangeDisplaySettings: " + [D]::ChangeDisplaySettings([ref]$d, 1)
