# Screenshot of the primary screen to C:\bench\shots\<name>.png (local diagnostics only, never into the repo).
param([string]$Name = "shot")
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
New-Item -ItemType Directory -Force C:\bench\shots | Out-Null
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
$g = [System.Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
$bmp.Save("C:\bench\shots\$Name.png"); "saved $Name $($b.Width)x$($b.Height)"
