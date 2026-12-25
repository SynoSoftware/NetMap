#Requires -Version 7.0
[CmdletBinding()]
param(
    [switch] $Scaffold,
    [string] $ISCCPath,
    [string] $Program
)

. (Join-Path $PSScriptRoot 'common.ps1')
if (-not $ISCCPath) {
    $compiler = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($compiler) { $ISCCPath = $compiler.Source }
    else {
        foreach ($directory in @($env:ProgramFiles, ${env:ProgramFiles(x86)})) {
            if (-not $directory) { continue }
            $candidate = Join-Path $directory 'Inno Setup 7/ISCC.exe'
            if (Test-Path -LiteralPath $candidate -PathType Leaf) {
                $ISCCPath = $candidate
                break
            }
        }
    }
}
if (-not $ISCCPath -or -not (Test-Path -LiteralPath $ISCCPath -PathType Leaf)) {
    throw 'Install Inno Setup 7, put ISCC.exe on PATH, or pass -ISCCPath.'
}
$ISCCPath = (Resolve-Path -LiteralPath $ISCCPath).Path
$compilerVersion = & $ISCCPath --version
if ($LASTEXITCODE -ne 0 -or ($compilerVersion -join ' ') -notmatch '\b(\d+)\.\d+') {
    throw 'Could not read the Inno Setup compiler engine version.'
}
if ([int]$Matches[1] -lt 7) {
    throw 'The installer requires Inno Setup 7 or newer.'
}

# Setup shows this version's notes in its What's new window, as rich text.
function ConvertTo-RichText {
    param([Parameter(Mandatory)][string] $Title, [Parameter(Mandatory)][string] $Markdown)

    $text = [regex]::Replace($Markdown, '[\\{}]|[^\x00-\x7F]', {
            param($match)
            $character = [int][char]$match.Value
            if ($character -le 127) { return '\' + $match.Value }
            if ($character -gt 32767) { $character -= 65536 }
            '\u{0}?' -f $character
        })
    $text = $text -replace '`([^`\r\n]+)`', '{\f1 $1}' -replace '\*\*([^*\r\n]+)\*\*', '{\b $1}'
    $paragraphs = foreach ($line in $text -split '\r?\n') {
        if (-not $line.Trim()) { continue }
        if ($line -match '^#{1,6} (.+)$') { '\pard\sb180\sa120\b\fs26 ' + $Matches[1] + '\b0\fs22\par' }
        elseif ($line.StartsWith('- ')) { '\pard\li240\fi-240\tx240\sa120\bullet\tab ' + $line.Substring(2) + '\par' }
        else { '\pard\sa160 ' + $line + '\par' }
    }
    '{\rtf1\ansi\deff0{\fonttbl{\f0 Segoe UI;}{\f1 Consolas;}}\fs22\pard\sa160\b ' + $Title +
    '\b0\par' + ($paragraphs -join "`n") + '}'
}

$title = "NetMap $((Get-Project).Version)"
$history = Get-Content -LiteralPath (Join-Path $ProjectRoot 'docs/WHATS-NEW.md') -Raw
$notes = [regex]::Match($history, "(?ms)^## $([regex]::Escape($title))\s*?\n(.*?)(?=^## |\z)").Groups[1].Value.Trim()
if (-not $notes) { throw "docs/WHATS-NEW.md has no entry for $title." }

$package = & (Join-Path $PSScriptRoot 'package.ps1') -Scaffold:$Scaffold -Program $Program
$notesFile = Join-Path $package.OutputDirectory 'WhatsNew.rtf'
Set-Content -LiteralPath $notesFile -Encoding ascii -Value (ConvertTo-RichText $title $notes)
$setup = "NetMap-$($package.Version)-x64$(if ($Scaffold) { '-scaffold' })-Setup"
$arguments = @(
    '--quiet-progress',
    "--define=AppVersion=$($package.Version)",
    "--define=AppFileVersion=$($package.FileVersion)",
    "--define=PayloadDir=$($package.Payload)",
    "--define=WhatsNewFile=$notesFile",
    "--output-dir=$($package.OutputDirectory)",
    "--output-filename=$setup",
    (Join-Path $ProjectRoot 'installer/netmap.iss')
)
& $ISCCPath @arguments | Out-Host
if ($LASTEXITCODE -ne 0) { throw "Inno Setup compilation failed (exit $LASTEXITCODE)." }
Join-Path $package.OutputDirectory "$setup.exe"
