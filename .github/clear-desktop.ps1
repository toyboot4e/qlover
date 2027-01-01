# Closes the windows that the image of `windows-11-arm` has open over the desktop, as they keep the focus from the tests:
# https://github.com/actions/runner-images/issues/14069
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'This changes the settings of Windows, so it only runs on GitHub Actions.' }

# The image starts `wsl.exe --update` in a new terminal every 90 seconds or so. With a debugger set, Windows starts that
# instead, and this one exits at once.
$wsl = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\wsl.exe'
New-Item -Path $wsl -Force | Out-Null
Set-ItemProperty -Path $wsl -Name Debugger -Value "$env:windir\System32\systray.exe"

# Without the policy, the privacy settings of the first logon come back.
$oobe = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE'
New-Item -Path $oobe -Force | Out-Null
Set-ItemProperty -Path $oobe -Name DisablePrivacyExperience -Type DWord -Value 1

foreach ($name in 'wsl', 'UserOOBEBroker', 'WWAHost') {
    Get-Process -Name $name -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction Continue
}

Add-Type -Namespace Qlover -Name Window -MemberDefinition @'
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
'@

# The Start menu can open only after the privacy settings are gone, so the desktop has to stay clear for a while.
$clear = 0
foreach ($attempt in 1..30) {
    Start-Sleep -Seconds 1
    $id = [uint32]0
    [Qlover.Window]::GetWindowThreadProcessId([Qlover.Window]::GetForegroundWindow(), [ref]$id) | Out-Null
    $name = (Get-Process -Id $id -ErrorAction SilentlyContinue).ProcessName
    Write-Host "in front: $name"
    if ($name -in 'StartMenuExperienceHost', 'SearchHost', 'ShellExperienceHost') {
        $clear = 0
        # Windows starts these again if they are stopped, but Escape closes them.
        [Qlover.Window]::keybd_event(0x1B, 0, 0, [UIntPtr]::Zero)
        [Qlover.Window]::keybd_event(0x1B, 0, 2, [UIntPtr]::Zero)
    } elseif ($name -eq 'WWAHost') {
        $clear = 0
        Stop-Process -Id $id -Force -ErrorAction Continue
    } elseif (++$clear -eq 5) {
        exit 0
    }
}
throw "The desktop is not clear: $name is in front."
