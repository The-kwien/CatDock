# Extract-HiResIcon.ps1 — 提取 exe/dll/lnk 的高清图标并保存为 PNG
# 用法: .\Extract-HiResIcon.ps1 -Path "C:\path\to\app.exe" -Size 256 -Out "icon.png" -Index 0
param(
    [Parameter(Mandatory=$true)][string]$Path,
    [int]$Size = 256,
    [string]$Out = "",
    [int]$Index = 0
)

$ErrorActionPreference = "Stop"
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class IconExtract {
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    public static extern int SHDefExtractIcon(string pszIconFile, int iIndex, uint pwFlags,
        out IntPtr phiconLarge, out IntPtr phiconSmall, uint nIconSize);
    [DllImport("user32.dll")]
    public static extern bool DestroyIcon(IntPtr hIcon);
    [DllImport("gdiplus.dll")]
    public static extern int GdipCreateBitmapFromHICON(IntPtr hicon, out IntPtr bitmap);
    [DllImport("gdiplus.dll", CharSet = CharSet.Unicode)]
    public static extern int GdipSaveImageToFile(IntPtr image, string filename, ref Guid clsidEncoder, IntPtr encoderParams);
    [DllImport("gdiplus.dll")]
    public static extern int GdipDisposeImage(IntPtr image);
    [DllImport("gdiplus.dll")]
    public static extern int GdiplusStartup(out IntPtr token, ref StartupInput input, IntPtr output);
    [DllImport("gdiplus.dll")]
    public static extern int GdiplusShutdown(IntPtr token);
    [StructLayout(LayoutKind.Sequential)]
    public struct StartupInput {
        public int GdiplusVersion;
        public IntPtr DebugEventCallback;
        public bool SuppressBackgroundThread;
        public bool SuppressExternalCodecs;
    }
}
"@

# 启动 GDI+
$token = [IntPtr]::Zero
$input = New-Object IconExtract+StartupInput
$input.GdiplusVersion = 1
[void][IconExtract]::GdiplusStartup([ref]$token, [ref]$input, [IntPtr]::Zero)

try {
    # nIconSize = MAKELONG(size, size) —— Nexus 内部同款调用
    $nIconSize = [uint32](($Size -shl 16) -bor ($Size -band 0xFFFF))
    $hIcon = [IntPtr]::Zero; $hSmall = [IntPtr]::Zero
    $hr = [IconExtract]::SHDefExtractIcon($Path, $Index, 0, [ref]$hIcon, [ref]$hSmall, $nIconSize)
    if ($hr -ne 0 -or $hIcon -eq [IntPtr]::Zero) { throw "SHDefExtractIcon 失败: HRESULT=0x$($hr.ToString('X8'))" }

    $bmp = [IntPtr]::Zero
    [void][IconExtract]::GdipCreateBitmapFromHICON($hIcon, [ref]$bmp)
    [void][IconExtract]::DestroyIcon($hIcon)
    [void][IconExtract]::DestroyIcon($hSmall)
    if ($bmp -eq [IntPtr]::Zero) { throw "HICON 转 Bitmap 失败" }

    if (-not $Out) { $Out = Join-Path (Get-Location) ("{0}_{1}.png" -f [IO.Path]::GetFileNameWithoutExtension($Path), $Size) }
    # PNG 编码器 CLSID {557CF406-1A04-11D3-9A73-0000F81EF32E}
    $pngClsid = [Guid]"557CF406-1A04-11D3-9A73-0000F81EF32E"
    $hr2 = [IconExtract]::GdipSaveImageToFile($bmp, $Out, [ref]$pngClsid, [IntPtr]::Zero)
    [void][IconExtract]::GdipDisposeImage($bmp)
    if ($hr2 -ne 0) { throw "保存失败: 0x$($hr2.ToString('X8'))" }
    Write-Host "已保存: $Out ($($Size)x$($Size))"
}
finally {
    [void][IconExtract]::GdiplusShutdown($token)
}
