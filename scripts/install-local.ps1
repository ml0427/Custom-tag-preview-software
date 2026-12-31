# Install a completed local NSIS build over this user's existing installation.
[CmdletBinding(SupportsShouldProcess)]
param()

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$config = Get-Content -LiteralPath (Join-Path $root 'src-tauri\tauri.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$release = Join-Path $root 'src-tauri\target\release'
$binary = Get-Item -LiteralPath (Join-Path $release 'app.exe')
$installer = Get-Item -LiteralPath (Join-Path $release "bundle\nsis\$($config.productName)_$($config.version)_x64-setup.exe")
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\comic-manager'
$registration = Get-ItemProperty -LiteralPath $key
$directory = $registration.InstallLocation.Trim('"')
$target = Join-Path $directory 'app.exe'
$current = Get-Item -LiteralPath $target
if ($registration.DisplayName -ne $config.productName -or
    $current.VersionInfo.ProductName -ne $config.productName -or
    $binary.VersionInfo.ProductName -ne $config.productName -or
    $binary.VersionInfo.ProductVersion -ne $config.version -or
    $installer.LastWriteTimeUtc -lt $binary.LastWriteTimeUtc) {
    throw 'The registered application, build or installer does not match this project.'
}
$expected = (Get-FileHash -LiteralPath $binary.FullName -Algorithm SHA256).Hash

function Get-InstalledExplorerProcess {
    foreach ($process in (Get-Process -Name app -ErrorAction SilentlyContinue)) {
        if ($process.Path -ne $target) {
            # The NSIS running-app check may match another process by basename.
            throw "Another app.exe is running (PID $($process.Id)). It has not been closed."
        }
        $process
    }
}

$running = @(Get-InstalledExplorerProcess)
if (-not $PSCmdlet.ShouldProcess($target, "Close, update with $($installer.Name), verify and reopen")) { return }
# MainWindowHandle can point at the single-instance helper. Address only
# visible Tauri windows belonging to the already verified process.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class InstalledExplorerWindows {
    delegate bool Callback(IntPtr hwnd, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumWindows(Callback callback, IntPtr data);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out int pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder value, int length);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder value, int length);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr hwnd, uint message, IntPtr w, IntPtr l);

    static bool Visit(int pid, Func<IntPtr, bool> action) {
        bool found = false;
        EnumWindows((hwnd, unused) => {
            int owner;
            GetWindowThreadProcessId(hwnd, out owner);
            if (owner != pid || !IsWindowVisible(hwnd)) return true;
            var name = new StringBuilder(256);
            GetClassName(hwnd, name, name.Capacity);
            if (name.ToString() == "Tauri Window" && action(hwnd)) found = true;
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static void RequestClose(int pid) {
        const uint WM_CLOSE = 0x0010;
        Visit(pid, hwnd => PostMessage(hwnd, WM_CLOSE, IntPtr.Zero, IntPtr.Zero));
    }

    public static bool HasTitle(int pid, string expected) {
        return Visit(pid, hwnd => {
            var title = new StringBuilder(512);
            GetWindowText(hwnd, title, title.Capacity);
            return title.ToString() == expected;
        });
    }
}
'@

$deadline = (Get-Date).AddSeconds(30)
while ($running.Count) {
    foreach ($process in $running) {
        if ($process.HasExited) { continue }
        Write-Host "Requesting normal close of PID $($process.Id)"
        [InstalledExplorerWindows]::RequestClose($process.Id)
        [void]$process.WaitForExit(5000)
    }
    $running = @(Get-InstalledExplorerProcess)
    if ($running.Count -and (Get-Date) -ge $deadline) {
        throw 'The application is still running. Check for pending file operations before retrying. No update was installed.'
    }
}

# NSIS requires /D to come last, without quotes even for paths with spaces.
$setup = Start-Process -FilePath $installer.FullName -ArgumentList "/S /UPDATE /D=$directory" -WindowStyle Hidden -Wait -PassThru
if ($setup.ExitCode -ne 0) { throw "Installer exited with code $($setup.ExitCode)." }
if ((Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash -ne $expected -or
    (Get-ItemProperty -LiteralPath $key).DisplayVersion -ne $config.version) {
    throw 'The installed executable or registry version differs from the build.'
}

$opened = Start-Process -FilePath $target -WorkingDirectory $directory -PassThru
$deadline = (Get-Date).AddSeconds(45)
do {
    Start-Sleep -Milliseconds 500
    $opened.Refresh()
    if ($opened.HasExited) { throw 'The updated application exited during startup.' }
    if ($opened.Responding -and [InstalledExplorerWindows]::HasTitle($opened.Id, $config.app.windows[0].title)) {
        Write-Host "Verified $($config.app.windows[0].title) (PID $($opened.Id))"
        Write-Host "$target SHA256 $expected"
        return
    }
} while ((Get-Date) -lt $deadline)
throw "Installed, but the expected window title was not detected: $($opened.MainWindowTitle)"
