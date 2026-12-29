# generate placeholder multi-size .ico (moss-green square, su-jian style)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
# resolve repo root relative to this script (..\..), avoiding CJK-path hardcoding
$iconsDir = Join-Path (Join-Path (Split-Path -Parent $PSScriptRoot) 'web') 'src-tauri\icons'
New-Item -ItemType Directory -Force -Path $iconsDir | Out-Null
$outPath = Join-Path $iconsDir 'icon.ico'
$sizes = @(16, 24, 32, 48, 64, 128)
$ms = New-Object System.IO.MemoryStream
$bw = New-Object System.IO.BinaryWriter($ms)
# ICONDIR
$bw.Write([uint16]0)            # reserved
$bw.Write([uint16]1)            # type: icon
$bw.Write([uint16]$sizes.Count) # count
# image entries (data written after header; compute offset = 6 + 16*count)
$pngs = @()
$offset = 6 + 16 * $sizes.Count
foreach ($s in $sizes) {
    $bmp = New-Object System.Drawing.Bitmap($s, $s)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.Clear([System.Drawing.Color]::FromArgb(110, 122, 98))  # --moss-500 gray-moss
    $g.Dispose()
    $ims = New-Object System.IO.MemoryStream
    $bmp.Save($ims, [System.Drawing.Imaging.ImageFormat]::Png)
    $pngs += ,@($s, $ims.ToArray())
    $bmp.Dispose()
}
foreach ($p in $pngs) {
    $s = $p[0]
    $png = $p[1]
    $bw.Write([byte]($s -band 0xFF))   # width (256 -> 0, we cap at 128)
    $bw.Write([byte]($s -band 0xFF))   # height
    $bw.Write([byte]0)                 # palette
    $bw.Write([byte]0)                 # reserved
    $bw.Write([uint16]1)               # color planes
    $bw.Write([uint16]32)              # bpp
    $bw.Write([uint32]$png.Length)     # data size
    $bw.Write([uint32]$offset)         # data offset
    $offset += $png.Length
}
foreach ($p in $pngs) {
    $bw.Write($p[1])
}
$bw.Flush()
[System.IO.File]::WriteAllBytes($outPath, $ms.ToArray())
Write-Output ("ico written: " + (Get-Item $outPath).Length + " bytes, " + $sizes.Count + " sizes")
