# An update must replace a phoecord.exe that something holds while the setup copies files. 1.5.8's
# setup skipped it without a word and left the old program beside the new loader.
# Run by .github/actions/pack on the Windows runner. It installs PhoeCord for the current user, so
# on a PC of your own it replaces the installed one.
param(
    [Parameter(Mandatory)][string]$Setup,
    # The phoecord.exe the setup carries.
    [Parameter(Mandatory)][string]$Expect,
    # The loader it carries, copied just before phoecord.exe.
    [Parameter(Mandatory)][string]$Loader,
    [string]$Dir = "$env:LOCALAPPDATA\PhoeCord"
)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $Dir 'phoecord.exe'
$dll = Join-Path $Dir 'loader\version.dll'
$flags = '/S', '/NODESKTOP', "/D=$Dir"
$want = (Get-FileHash $Expect).Hash

function Install-Setup {
    $p = Start-Process $Setup -ArgumentList $flags -PassThru
    if (-not $p.WaitForExit(120000)) { throw 'the setup did not end in 120 s' }
}

Install-Setup
if ((Get-FileHash $exe).Hash -ne $want) { throw 'a plain install did not write phoecord.exe' }
Get-Process phoecord -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 500

# A harmless stand-in for the old program, held open for reading only: it can be neither written
# nor renamed until it is let go.
Copy-Item "$env:SystemRoot\System32\where.exe" $exe -Force
Remove-Item $dll -Force
$held = [IO.File]::Open($exe, 'Open', 'Read', 'Read')
try {
    $p = Start-Process $Setup -ArgumentList $flags -PassThru
    # phoecord.exe comes right after the loader: from the loader's last byte on, keep it for a
    # while longer, but well under the 5 s the setup tries for.
    $size = (Get-Item $Loader).Length
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not ((Test-Path $dll) -and [IO.FileInfo]::new($dll).Length -ge $size)) {
        if ($clock.Elapsed.TotalSeconds -gt 90) { throw 'the setup wrote no loader in 90 s' }
        Start-Sleep -Milliseconds 50
    }
    Start-Sleep -Milliseconds 2500
} finally {
    $held.Dispose()
}
if (-not $p.WaitForExit(120000)) { throw 'the setup did not end in 120 s' }
if ($p.ExitCode -ne 0) { throw "the setup ended with $($p.ExitCode)" }
if ((Get-FileHash $exe).Hash -ne $want) { throw 'the setup left the old phoecord.exe beside the new loader' }
Write-Host 'a held phoecord.exe was replaced'
