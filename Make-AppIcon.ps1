# 从 src/data/app.png 生成多尺寸 src/data/app.ico（供 build.rs 嵌入 exe）。
#
# 用法（在仓库根目录）：
#     powershell -ExecutionPolicy Bypass -File .\Make-AppIcon.ps1
#
# ICO 内含 16/24/32/48/64/128/256 七个尺寸，使用 32bpp BMP 条目 + Alpha 通道，
# 兼容资源管理器、任务栏、托盘等所有系统场景（PNG 压缩条目在部分旧 API 上不兼容）。

param(
    [string]$Source = "src/data/app.png",
    [string]$Destination = "src/data/app.ico"
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$sourcePath = (Resolve-Path $Source).Path
$destinationPath = Join-Path (Resolve-Path (Split-Path $Destination -Parent)).Path (Split-Path $Destination -Leaf)
$sizes = @(16, 24, 32, 48, 64, 128, 256)

$sourceImage = [System.Drawing.Image]::FromFile($sourcePath)
$entries = New-Object System.Collections.ArrayList

foreach ($size in $sizes) {
    $bitmap = New-Object System.Drawing.Bitmap $size, $size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
    $graphics.DrawImage($sourceImage, 0, 0, $size, $size)
    $graphics.Dispose()

    # XOR 数据：32bpp BGRA，自下而上（DIB 约定）。
    $xor = New-Object System.IO.MemoryStream
    $writer = New-Object System.IO.BinaryWriter $xor
    for ($y = $size - 1; $y -ge 0; $y--) {
        for ($x = 0; $x -lt $size; $x++) {
            $color = $bitmap.GetPixel($x, $y)
            $writer.Write([byte]$color.B)
            $writer.Write([byte]$color.G)
            $writer.Write([byte]$color.R)
            $writer.Write([byte]$color.A)
        }
    }
    $writer.Flush()
    $xorBytes = $xor.ToArray()
    $writer.Dispose()
    $xor.Dispose()
    $bitmap.Dispose()

    # AND 掩码：每行按 32 位对齐，全 0（透明度由 Alpha 通道决定）。
    $maskStride = [int]([math]::Floor(($size + 31) / 32) * 4)
    $maskBytes = New-Object byte[] ($maskStride * $size)

    [void]$entries.Add(@{
        Size  = $size
        Xor   = $xorBytes
        Mask  = $maskBytes
        Bytes = 40 + $xorBytes.Length + $maskBytes.Length
    })
}
$sourceImage.Dispose()

$stream = [System.IO.File]::Create($destinationPath)
$writer = New-Object System.IO.BinaryWriter $stream
$writer.Write([UInt16]0)
$writer.Write([UInt16]1)
$writer.Write([UInt16]$sizes.Count)

$offset = 6 + 16 * $sizes.Count
foreach ($entry in $entries) {
    $dimension = if ($entry.Size -ge 256) { 0 } else { $entry.Size }
    $writer.Write([byte]$dimension)
    $writer.Write([byte]$dimension)
    $writer.Write([byte]0)   # 调色板颜色数
    $writer.Write([byte]0)   # 保留
    $writer.Write([UInt16]1) # 颜色平面
    $writer.Write([UInt16]32)
    $writer.Write([UInt32]$entry.Bytes)
    $writer.Write([UInt32]$offset)
    $offset += $entry.Bytes
}

foreach ($entry in $entries) {
    $writer.Write([UInt32]40)               # BITMAPINFOHEADER 大小
    $writer.Write([Int32]$entry.Size)       # biWidth
    $writer.Write([Int32]($entry.Size * 2)) # biHeight = XOR + AND
    $writer.Write([UInt16]1)                # biPlanes
    $writer.Write([UInt16]32)               # biBitCount
    $writer.Write([UInt32]0)                # BI_RGB
    $writer.Write([UInt32]($entry.Xor.Length + $entry.Mask.Length))
    $writer.Write([Int32]0)
    $writer.Write([Int32]0)
    $writer.Write([UInt32]0)
    $writer.Write([UInt32]0)
    $writer.Write($entry.Xor)
    $writer.Write($entry.Mask)
}
$writer.Flush()
$writer.Dispose()
$stream.Dispose()

$result = Get-Item $destinationPath
Write-Host ("已生成 {0}（{1} 字节，{2} 个尺寸）" -f $result.FullName, $result.Length, $sizes.Count)
