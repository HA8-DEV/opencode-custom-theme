param(
    [Parameter(Mandatory = $true)][int]$ProcessId,
    [Parameter(Mandatory = $true)][string]$OutPath
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Win32Capture {
  [StructLayout(LayoutKind.Sequential)]
  public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool fAttach);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdcBlt, uint nFlags);
}
"@

$handle = [IntPtr]::Zero
for ($i = 0; $i -lt 120; $i++) {
    $p = Get-Process -Id $ProcessId -ErrorAction SilentlyContinue
    if ($null -eq $p) { break }
    $p.Refresh()
    if ($p.MainWindowHandle -ne [IntPtr]::Zero) {
        $handle = $p.MainWindowHandle
        break
    }
    Start-Sleep -Milliseconds 500
}
if ($handle -eq [IntPtr]::Zero) {
    throw "main window handle not found for pid $ProcessId"
}

# Force the target window to the foreground (AttachThreadInput bypasses
# the foreground-lock that makes plain SetForegroundWindow a no-op from
# a background process).
$currentThread = [Win32Capture]::GetCurrentThreadId()
$targetThread = [Win32Capture]::GetWindowThreadProcessId($handle, [ref]0)
$foregroundThread = [Win32Capture]::GetWindowThreadProcessId([Win32Capture]::GetForegroundWindow(), [ref]0)
try {
    if ($targetThread -ne 0 -and $targetThread -ne $currentThread) {
        [Win32Capture]::AttachThreadInput($currentThread, $targetThread, $true) | Out-Null
    }
    if ($foregroundThread -ne 0 -and $foregroundThread -ne $currentThread -and $foregroundThread -ne $targetThread) {
        [Win32Capture]::AttachThreadInput($currentThread, $foregroundThread, $true) | Out-Null
    }
    if ([Win32Capture]::IsIconic($handle)) {
        [Win32Capture]::ShowWindow($handle, 9) | Out-Null
    } else {
        [Win32Capture]::ShowWindow($handle, 5) | Out-Null
    }
    [Win32Capture]::BringWindowToTop($handle) | Out-Null
    [Win32Capture]::SetForegroundWindow($handle) | Out-Null
} finally {
    if ($targetThread -ne 0 -and $targetThread -ne $currentThread) {
        [Win32Capture]::AttachThreadInput($currentThread, $targetThread, $false) | Out-Null
    }
    if ($foregroundThread -ne 0 -and $foregroundThread -ne $currentThread -and $foregroundThread -ne $targetThread) {
        [Win32Capture]::AttachThreadInput($currentThread, $foregroundThread, $false) | Out-Null
    }
}
Start-Sleep -Milliseconds 1200

$rect = New-Object Win32Capture+RECT
if (-not [Win32Capture]::GetWindowRect($handle, [ref]$rect)) {
    throw "GetWindowRect failed"
}
$w = $rect.Right - $rect.Left
$h = $rect.Bottom - $rect.Top
if ($w -le 0 -or $h -le 0) {
    throw "invalid window rect ${w}x${h}"
}

$dir = Split-Path -Parent $OutPath
if ($dir -and -not (Test-Path $dir)) {
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
}

function Save-PrintWindowCapture {
    $bitmap = New-Object System.Drawing.Bitmap($w, $h)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    try {
        $hdc = $graphics.GetHdc()
        try {
            $ok = [Win32Capture]::PrintWindow($handle, $hdc, 2)
        } finally {
            $graphics.ReleaseHdc($hdc)
        }
        if (-not $ok) { return $false }
        # Detect a blank/black print (hardware-accelerated surfaces):
        # sample a coarse grid and measure average brightness.
        $sum = 0.0
        $count = 0
        for ($y = 0; $y -lt 10; $y++) {
            for ($x = 0; $x -lt 10; $x++) {
                $px = $bitmap.GetPixel([int]($x * $w / 10), [int]($y * $h / 10))
                $sum += ($px.R + $px.G + $px.B) / 3.0
                $count++
            }
        }
        if ($count -eq 0 -or ($sum / $count) -lt 2.0) { return $false }
        $bitmap.Save($OutPath, [System.Drawing.Imaging.ImageFormat]::Png)
        return $true
    } finally {
        $graphics.Dispose()
        $bitmap.Dispose()
    }
}

function Save-ScreenCapture {
    $bitmap = New-Object System.Drawing.Bitmap($w, $h)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.CopyFromScreen($rect.Left, $rect.Top, 0, 0, (New-Object System.Drawing.Size($w, $h)))
        $bitmap.Save($OutPath, [System.Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $graphics.Dispose()
        $bitmap.Dispose()
    }
}

if (Save-PrintWindowCapture) {
    Write-Output "captured ${w}x${h} via PrintWindow -> $OutPath"
} else {
    Save-ScreenCapture
    Write-Output "captured ${w}x${h} via CopyFromScreen -> $OutPath"
}
