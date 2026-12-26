#Requires -Version 7.0
# Walks the real Setup: install, start, second start, update, both choices for
# the desktop background, another folder, unreachable city data and uninstall.
# It installs, changes and removes NetMap for the whole PC, so it runs only on a
# machine that is thrown away.
[CmdletBinding()]
param([Parameter(Mandatory)][string] $Setup)

$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'This check removes an installed NetMap. Run it on GitHub.' }
$Setup = (Resolve-Path -LiteralPath $Setup).Path

Add-Type -TypeDefinition @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class Native {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string kind, IntPtr title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string kind, IntPtr title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr window, StringBuilder text, int size);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr window, uint message, IntPtr first, IntPtr second);
    static IntPtr Window { get { return FindWindowW("NetMap.Window", IntPtr.Zero); } }
    public static bool Runs { get { return Window != IntPtr.Zero; } }
    public static bool Open { get { return IsWindowVisible(Window); } }
    public static void Command(int id) { PostMessageW(Window, 0x0111, (IntPtr)id, IntPtr.Zero); }
    public static string Title { get {
        var text = new StringBuilder(256);
        GetWindowTextW(Window, text, text.Capacity);
        return text.ToString();
    } }
    static IntPtr InWindow { get { return FindWindowExW(Window, IntPtr.Zero, "NetMap.Map", IntPtr.Zero); } }
    static IntPtr OnExplorer { get {
        foreach (var kind in new[] { "Progman", "WorkerW" }) {
            for (var host = IntPtr.Zero; (host = FindWindowExW(IntPtr.Zero, host, kind, IntPtr.Zero)) != IntPtr.Zero;) {
                var map = FindWindowExW(host, IntPtr.Zero, "NetMap.Desktop", IntPtr.Zero);
                if (map != IntPtr.Zero) return map;
                for (var inner = IntPtr.Zero; (inner = FindWindowExW(host, inner, "WorkerW", IntPtr.Zero)) != IntPtr.Zero;) {
                    map = FindWindowExW(inner, IntPtr.Zero, "NetMap.Desktop", IntPtr.Zero);
                    if (map != IntPtr.Zero) return map;
                }
            }
        }
        return IntPtr.Zero;
    } }
    public static bool Desktop { get { return OnExplorer != IntPtr.Zero; } }
    public static string Status { get {
        var text = new StringBuilder(8192);
        GetWindowTextW(InWindow, text, text.Capacity);
        return text.ToString();
    } }
}
'@

$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$approved = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'
$folder = Join-Path $env:ProgramFiles 'NetMap'
$program = Join-Path $folder 'netmap.exe'
$preferences = Join-Path $env:LOCALAPPDATA 'NetMap\preferences.txt'
$failures = [Collections.Generic.List[string]]::new()

function Check([string] $Name, [bool] $Passed, $Seen) {
    if ($Passed) { "PASS  $Name" } else { "FAIL  $Name  (saw: $Seen)"; $failures.Add($Name) }
}
function Wait-Until([scriptblock] $Condition, [int] $Seconds = 20) {
    $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
    while (-not (& $Condition)) {
        if ([DateTime]::UtcNow -gt $deadline) { return $false }
        Start-Sleep -Milliseconds 200
    }
    $true
}
function Get-Value([string] $Key) { (Get-ItemProperty -LiteralPath $Key -ErrorAction Ignore).NetMap }
function Get-Task { Get-ScheduledTask -TaskName NetMap -ErrorAction Ignore }
function Install([string[]] $Options) {
    $log = Join-Path $env:RUNNER_TEMP "setup-$([Guid]::NewGuid().ToString('N')).log"
    $process = Start-Process $Setup -ArgumentList (@('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=`"$log`"") + $Options) -PassThru
    if (-not $process.WaitForExit(90000)) { $process.Kill($true); Get-Content $log -Tail 40; throw 'Setup did not end.' }
    if ($process.ExitCode) { Get-Content $log -Tail 40 }
    $process.ExitCode
}
function Uninstall([string] $From) {
    $process = Start-Process (Join-Path $From 'unins000.exe') -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -PassThru
    $process.WaitForExit(60000) | Out-Null
    # The uninstaller removes itself last.
    Wait-Until { -not (Test-Path $From) } | Out-Null
}
function Exit-NetMap {
    [Native]::Command(101)
    Wait-Until { -not (Get-Process netmap -ErrorAction Ignore) } 20
}
function Save-Desktop([string] $Choice) {
    (Start-Process $program -ArgumentList '--save-desktop', $Choice -PassThru -Wait).ExitCode
}
# Each NetMap that runs: its command line, when it started and what started it.
function Get-Started {
    $running = Get-CimInstance Win32_Process -Filter "Name = 'netmap.exe'" | ForEach-Object {
        $parent = Get-Process -Id $_.ParentProcessId -ErrorAction Ignore
        '{0} at {1:HH:mm:ss.fff} by {2}' -f $_.CommandLine, $_.CreationDate, ($parent.Name ?? 'an ended process')
    }
    $running -join '; '
}

# This machine signed in only moments ago, so Explorer can still be starting the
# programs of this key. It must not start the NetMap that Setup adds to it, because
# the checks count every NetMap that runs.
$policy = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Policies\Explorer'
if (-not (Test-Path $policy)) { New-Item $policy -Force | Out-Null }
Set-ItemProperty $policy DisableCurrentUserRun 1 -Type DWord

'--- First install'
$code = Install
Check 'Setup ends well' ($code -eq 0) $code
Check 'The country data is installed' (Test-Path "$folder\assets\country.mmdb") 'no file'
Check 'The background is off' ((Get-Content $preferences) -contains 'desktop=false') (Get-Content $preferences -Raw)
Check 'NetMap does not start with Windows' ($null -eq (Get-Value $run)) (Get-Value $run)
$task = Get-Task
Check 'The task runs the installed collector' ($task.Actions.Execute -eq $program -and $task.Actions.Arguments -eq '--collector') $task.Actions.Execute
Check 'The task has administrator rights' ("$($task.Principal.RunLevel)" -eq 'Highest' -and "$($task.Principal.GroupId)" -match 'Administrators|S-1-5-32-544') "$($task.Principal.RunLevel) $($task.Principal.GroupId)"
Check 'The task starts on battery and has no time limit' (-not $task.Settings.DisallowStartIfOnBatteries -and -not $task.Settings.StopIfGoingOnBatteries -and $task.Settings.ExecutionTimeLimit -eq 'PT0S') $task.Settings.ExecutionTimeLimit
Check 'The task may run beside itself for a second person' ("$($task.Settings.MultipleInstances)" -eq 'Parallel') $task.Settings.MultipleInstances
Check 'A person may start the task but not change it' ($task.SecurityDescriptor -match '\(A;;(GRGX|FRFX|0x1200a9);;;IU\)') $task.SecurityDescriptor

'--- An update keeps the background that the person turns on'
Check 'Setup ends well with it' ((Install '/MERGETASKS="nodesktop"') -eq 0) 'failed'
Check 'The background is saved as on' ((Get-Content $preferences) -contains 'desktop=true') (Get-Content $preferences -Raw)
Check 'The update ends well' ((Install) -eq 0) 'failed'
Check 'The background stays on' ((Get-Content $preferences) -contains 'desktop=true') (Get-Content $preferences -Raw)
Check 'NetMap starts with Windows' ((Get-Value $run) -eq "`"$program`" --sign-in") (Get-Value $run)

'--- The task starts the collector, which ends without NetMap'
$scheduler = New-Object -ComObject Schedule.Service
$scheduler.Connect()
# As NetMap starts it: 4 is TASK_RUN_USE_SESSION_ID.
$scheduler.GetFolder('\').GetTask('NetMap').RunEx($null, 4, (Get-Process -Id $PID).SessionId, '') | Out-Null
$started = Wait-Until { Get-Process netmap -ErrorAction Ignore } 15
Check 'The collector starts' $started (Get-ScheduledTaskInfo -TaskName NetMap).LastTaskResult
Check 'It ends by itself' (Wait-Until { -not (Get-Process netmap -ErrorAction Ignore) } 25) (Get-Started)

'--- DB-IP is unreachable, so countries serve'
Add-Content "$env:SystemRoot\System32\drivers\etc\hosts" "`n127.0.0.1 download.db-ip.com"
Clear-DnsClientCache
Start-Process $program -ArgumentList '--sign-in'
Check 'NetMap runs' (Wait-Until { [Native]::Runs }) 'no window'
Check 'The window stays closed' (-not (Wait-Until { [Native]::Open } 5)) 'an open window'
"The map is on the desktop: $(Wait-Until { [Native]::Desktop } 15). Explorer runs: $([bool](Get-Process explorer -ErrorAction Ignore))."
$located = Wait-Until { [Native]::Status -match '[1-9]\d* on the map' } 60
Check 'Places show without city data' $located ([Native]::Status)
Check 'The city data is really missing' (-not (Test-Path "$env:LOCALAPPDATA\NetMap\city.mmdb")) 'city.mmdb'

Start-Process $program -ArgumentList '--sign-in' -Wait
Check 'One NetMap runs after a second sign-in start' (@(Get-Process netmap).Count -eq 1) @(Get-Process netmap).Count
'--- A second start opens the map of the first'
$second = Start-Process $program -PassThru
Check 'The second start ends' ($second.WaitForExit(15000)) 'still runs'
Check 'It ends well' ($second.ExitCode -eq 0) $second.ExitCode
Check 'The map opens' (Wait-Until { [Native]::Open } 10) 'hidden'
Check 'The window has its name' ([Native]::Title -eq 'NetMap') ([Native]::Title)
Check 'One NetMap runs' (@(Get-Process netmap).Count -eq 1) @(Get-Process netmap).Count

'--- A start straight after Exit'
[Native]::Command(101)
$again = Start-Process $program -PassThru
Start-Sleep -Seconds 1
Check 'NetMap runs again' (Wait-Until { [Native]::Runs -and @(Get-Process netmap -ErrorAction Ignore).Count -eq 1 } 20) @(Get-Process netmap -ErrorAction Ignore).Count
Check 'It is the new one' (-not $again.HasExited) $again.ExitCode
Check 'Its window opens, although the map is the background' (Wait-Until { [Native]::Open } 15) 'hidden'
Start-Sleep -Seconds 3
Check 'It stays open' ([Native]::Open) 'hidden'

'--- The menu turns the background off, and the start with Windows with it'
Wait-Until { [Native]::Status -match 'on the map' } 60 | Out-Null
[Native]::Command(111)
Check 'The background is saved as off' (Wait-Until { (Get-Content $preferences) -contains 'desktop=false' }) (Get-Content $preferences -Raw)
Check 'NetMap no longer starts with Windows' ($null -eq (Get-Value $run)) (Get-Value $run)

'--- An update over the running NetMap keeps the choice'
$code = Install
Check 'The update ends well' ($code -eq 0) $code
Check 'It closed NetMap' (-not (Get-Process netmap -ErrorAction Ignore)) 'still runs'
Check 'The background stays off' ((Get-Content $preferences) -contains 'desktop=false') (Get-Content $preferences -Raw)
Check 'The start with Windows stays off' ($null -eq (Get-Value $run)) (Get-Value $run)

Check 'The administrator rights stay on' ($null -ne (Get-Task)) 'no task'

'--- The person takes the administrator rights away, and gives them again'
Check 'Setup ends well without them' ((Install '/MERGETASKS="!administrator"') -eq 0) 'failed'
Check 'There is no task' ($null -eq (Get-Task)) 'a task'
Check 'An update keeps them off' ((Install) -eq 0 -and $null -eq (Get-Task)) 'a task'
Check 'Setup ends well with them' ((Install '/MERGETASKS="noadministrator"') -eq 0) 'failed'
Check 'The task runs the collector again' ((Get-Task).Actions.Execute -eq $program) 'none'
Check 'The background stays off meanwhile' ((Get-Content $preferences) -contains 'desktop=false') (Get-Content $preferences -Raw)

'--- A start that the person turned off in Windows'
New-Item $approved -Force | Out-Null
Set-ItemProperty $approved NetMap ([byte[]](3, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1))
Check 'Turning the background on ends well' ((Save-Desktop on) -eq 0) 'failed'
Check 'It is newer than the old choice in Windows' ($null -eq (Get-Value $approved)) 'still turned off'
Set-ItemProperty $approved NetMap ([byte[]](3, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1))
Save-Desktop on | Out-Null
Check 'A later choice in Windows stays' ($null -ne (Get-Value $approved)) 'removed'
Remove-ItemProperty $approved NetMap
Remove-ItemProperty $run NetMap
Start-Process $program
Check 'NetMap restores a missing entry' (Wait-Until { (Get-Value $run) -eq "`"$program`" --sign-in" }) (Get-Value $run)
Exit-NetMap | Out-Null

'--- Damaged settings'
Set-Content $preferences 'damaged'
Remove-ItemProperty $run NetMap
$read = (Start-Process $program -ArgumentList '--read-desktop' -PassThru -Wait).ExitCode
Check 'Setup reads the default' ($read -eq 11) $read
Start-Process $program
Check 'NetMap still starts' (Wait-Until { [Native]::Runs }) 'no window'
Start-Sleep -Seconds 5
Check 'Unreadable settings do not change the start' ($null -eq (Get-Value $run)) (Get-Value $run)
Exit-NetMap | Out-Null
Check 'Setup repairs them' ((Install) -eq 0 -and (Get-Content $preferences) -contains 'desktop=false') (Get-Content $preferences -Raw)

'--- Another copy leaves the installed one alone'
Save-Desktop on | Out-Null
$copy = Join-Path $env:RUNNER_TEMP 'copy'
Copy-Item $folder $copy -Recurse
Start-Process "$copy\netmap.exe" -ArgumentList '--save-desktop', 'off' -Wait
Check 'The start with Windows stays' ((Get-Value $run) -eq "`"$program`" --sign-in") (Get-Value $run)
Save-Desktop on | Out-Null

$entry = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{FD9BEE48-5BB4-4EF0-BCE9-1A83362DD084}_is1'
'--- An update into a folder that other programs can write to'
$other = 'C:\Other & more\NetMap'
Start-Process $program
Wait-Until { [Native]::Runs } | Out-Null
$code = Install "/DIR=`"$other`""
Check 'Setup ends well there' ($code -eq 0 -and (Test-Path "$other\netmap.exe")) $code
Check 'The earlier copy is gone' (Wait-Until { -not (Test-Path $folder) }) (Get-ChildItem $folder -ErrorAction Ignore)
Check 'Windows lists the new folder' ((Get-ItemProperty $entry).InstallLocation.TrimEnd('\') -eq $other) (Get-ItemProperty $entry).InstallLocation
Check 'It makes no task' ($null -eq (Get-Task)) 'a task'
Check 'NetMap starts with Windows from there' ((Get-Value $run) -eq "`"$other\netmap.exe`" --sign-in") (Get-Value $run)
Check 'The settings stay' ((Get-Content $preferences) -contains 'desktop=true') (Get-Content $preferences -Raw)

'--- An update back into Program Files'
$code = Install "/DIR=`"$folder`""
Check 'Setup ends well' ($code -eq 0 -and (Test-Path $program)) $code
Check 'The other copy is gone' (Wait-Until { -not (Test-Path $other) }) (Get-ChildItem $other -ErrorAction Ignore)
Check 'The task is back' ((Get-Task).Actions.Execute -eq $program) 'none'
Check 'NetMap starts with Windows' ((Get-Value $run) -eq "`"$program`" --sign-in") (Get-Value $run)

'--- Uninstall while NetMap runs'
Start-Process $program
Wait-Until { [Native]::Runs } | Out-Null
Uninstall $folder
Check 'NetMap is closed' (-not (Get-Process netmap -ErrorAction Ignore)) 'still runs'
Check 'The folder is gone' (-not (Test-Path $folder)) (Get-ChildItem $folder -ErrorAction Ignore)
Check 'The start with Windows is gone' ($null -eq (Get-Value $run)) (Get-Value $run)
Check 'The task is gone' ($null -eq (Get-Task)) 'still there'
Check 'The settings stay' ((Get-Content $preferences) -contains 'desktop=true') 'gone'

'--- A new installation starts without the background again'
Check 'Setup ends well' ((Install) -eq 0) 'failed'
Check 'The background is off' ((Get-Content $preferences) -contains 'desktop=false') (Get-Content $preferences -Raw)

"`n$($failures.Count) failed"
exit [int]($failures.Count -gt 0)
