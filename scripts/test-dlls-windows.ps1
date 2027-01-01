# Checks that Pulse takes Windows' DLLs from Windows' own folder, whatever is beside it. It runs a
# portable copy from a folder of its own in the temp folder, once to see which DLLs it uses and once
# with a copy of each beside it, and lists any that were taken from there.
#
# It sees only what's loaded in those seconds: not what a file's properties or opening a folder
# brings in.
#
# It opens Pulse for some seconds and ends it again, so run it on the desktop of a test PC, with no
# other Pulse running.
#
#   pwsh scripts/test-dlls-windows.ps1                         # target\release\pulse.exe
#   pwsh scripts/test-dlls-windows.ps1 dist\Pulse-1.5.0-Portable.exe

param([string]$Exe = (Join-Path $PSScriptRoot '..\target\release\pulse.exe'), [int]$Seconds = 9)

$ErrorActionPreference = 'Stop'
$source = (Resolve-Path $Exe).Path
$folder = Join-Path ([IO.Path]::GetTempPath()) "pulse-dll-test-$PID"
$system = [Environment]::SystemDirectory
# Used now and then, so a short run may not show them.
$more = 'cryptbase', 'cryptsp', 'dnsapi', 'edputil', 'iertutil', 'iphlpapi', 'netutils', 'profapi', 'rsaenh', 'urlmon', 'userenv', 'version', 'winhttp', 'winmm', 'winsta', 'wldp', 'wtsapi32'

# Runs Pulse with copies of `$names` beside it. Gives the paths of the DLLs it had loaded.
function Modules([string]$renderer, [string[]]$names) {
    if (Test-Path $folder) { Remove-Item $folder -Recurse -Force }
    New-Item -ItemType Directory $folder | Out-Null
    # "Portable" in the name keeps its settings beside it.
    $program = Join-Path $folder 'Pulse-dll-test-Portable.exe'
    Copy-Item $source $program
    $settings = Join-Path $folder 'Pulse settings'
    New-Item -ItemType Directory $settings | Out-Null
    Set-Content (Join-Path $settings 'settings.json') "{`"renderer`":`"$renderer`",`"check_updates`":false}"
    foreach ($name in $names) {
        $dll = Join-Path $system $name
        if (Test-Path $dll) { Copy-Item $dll $folder }
    }
    $process = Start-Process $program -WorkingDirectory $folder -PassThru
    $null = $process.Handle
    if ($process.WaitForExit($Seconds * 1000)) { throw ('Pulse ended by itself with 0x{0:X}. Is another copy running?' -f $process.ExitCode) }
    $process.Refresh()
    $paths = $process.Modules | ForEach-Object FileName
    $process.Kill()
    $null = $process.WaitForExit(5000)
    $paths
}

$fails = 0
try {
    foreach ($renderer in 'software', 'gpu') {
        $used = Modules $renderer @() | Where-Object { $_ -like '*.dll' } | Split-Path -Leaf
        $names = @($used) + @($more | ForEach-Object { "$_.dll" }) | Sort-Object -Unique
        $beside = @(Modules $renderer $names | Where-Object { $_ -like "*\$(Split-Path $folder -Leaf)\*.dll" } | Split-Path -Leaf)
        if ($beside) { "  FAIL $renderer took $($beside -join ', ') from its own folder"; $fails++ } else { "  ok   $renderer took none of $($names.Count) from its own folder" }
    }
} finally {
    Start-Sleep 1
    Remove-Item $folder -Recurse -Force -ErrorAction SilentlyContinue
}
if ($fails) { exit 1 }
