#Requires -Version 7.0
# What the native check scripts do the same way. Each script stops the test it
# started in its own `finally`.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Test-Administrator {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    try { [Security.Principal.WindowsPrincipal]::new($identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator) }
    finally { $identity.Dispose() }
}

function New-EvidenceDirectory([string] $Path) {
    if (Test-Path -LiteralPath $Path) { throw 'Use a new evidence directory.' }
    New-Item -ItemType Directory -Path $Path | Out-Null
    (Resolve-Path -LiteralPath $Path).Path
}

# The NetMap folder of an isolated LOCALAPPDATA, with the fixture preferences.
function New-IsolatedProfile([string] $LocalAppData) {
    $directory = Join-Path $LocalAppData 'NetMap'
    New-Item -ItemType Directory -Path $directory | Out-Null
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'fixtures/preferences.txt') -Destination $directory
    $directory
}

# Runs one ignored test and notes its process in $Record.
function Start-Test([string] $Executable, [string] $Name, [string] $Stdout, [string] $Stderr, $Record) {
    $process = Start-Process -FilePath $Executable -ArgumentList @('--ignored', '--exact', $Name, '--nocapture', '--test-threads=1') `
        -WindowStyle Hidden -RedirectStandardOutput $Stdout -RedirectStandardError $Stderr -PassThru
    $Record.ProcessId = $process.Id
    $Record.StartedUtc = $process.StartTime.ToUniversalTime().ToString('o')
    $process
}

function Wait-Test($Process, [int] $Seconds, $Record, [string] $Failure) {
    if (-not $Process.WaitForExit($Seconds * 1000)) {
        $Record.TimedOut = $true
        throw $Failure
    }
}

function Stop-Test($Process) {
    if (-not $Process.HasExited) { $Process.Kill(); $Process.WaitForExit(5000) | Out-Null }
}

function Require-Event($Events, [string] $Name) {
    $found = @($Events | Where-Object event -EQ $Name)
    if ($found.Count -ne 1) { throw "Expected exactly one event '$Name'." }
    $found[0]
}
