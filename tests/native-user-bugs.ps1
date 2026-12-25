#Requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $Executable,
    [Parameter(Mandatory)][string] $EvidenceDirectory,
    [switch] $Settings,
    [switch] $SkipCity,
    [switch] $SettingsOnly
)

# Production HWND journey outside the virtual desktop. No injected/global input,
# visible maximize/fullscreen, elevation, Explorer changes or production profile writes.
# -Settings also opens owned native dialogs, which may appear briefly before
# being moved offscreen; it never types into or activates other applications.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($SettingsOnly) { $Settings = $true; $SkipCity = $true }
$Executable = (Resolve-Path -LiteralPath $Executable).Path
if (Test-Path -LiteralPath $EvidenceDirectory) { throw 'Use a new evidence directory.' }
New-Item -ItemType Directory -Path $EvidenceDirectory | Out-Null
$EvidenceDirectory = (Resolve-Path -LiteralPath $EvidenceDirectory).Path
$profileDirectory = Join-Path $EvidenceDirectory 'NetMap'
New-Item -ItemType Directory -Path $profileDirectory | Out-Null
@'
NetMap preferences 1
detail=countries
speeds=bottom-right
bright=15
fade=5
origin=manual
latitude=0
longitude=0
desktop=false
monitor=
theme=system
show_memory=false
show_cpu=false
excluded=C:\Apps\example.exe
'@ | Set-Content -LiteralPath (Join-Path $profileDirectory 'preferences.txt') -Encoding utf8NoBOM

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
[ComImport, Guid("618736E0-3C3D-11CF-810C-00AA00389B71"), InterfaceType(ComInterfaceType.InterfaceIsIDispatch)]
interface UserBugsStatusHelp {
    [DispId(-5008)] string this[[MarshalAs(UnmanagedType.Struct)] object child] { [return: MarshalAs(UnmanagedType.BStr)] get; }
}
[ComImport, Guid("618736E0-3C3D-11CF-810C-00AA00389B71"), InterfaceType(ComInterfaceType.InterfaceIsIDispatch)]
interface UserBugsStatusNames {
    [DispId(-5001)] int ChildCount { get; }
    [DispId(-5003)] string this[[MarshalAs(UnmanagedType.Struct)] object child] { [return: MarshalAs(UnmanagedType.BStr)] get; }
}
public static class UserBugsProof {
    delegate bool Callback(IntPtr window, IntPtr parameter);
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct Point { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] public struct Placement {
        public uint Length, Flags, ShowCmd;
        public Point Minimum, Maximum;
        public Rect Normal;
    }
    [StructLayout(LayoutKind.Sequential)] struct MonitorInfo { public uint Size; public Rect Monitor, Work; public uint Flags; }
    public sealed class NativeWindowState {
        public int Style, ExtendedStyle;
        public bool Visible;
        public Placement Placement;
        public Rect Bounds, Monitor;
    }
    public sealed class StatusChild {
        public string Variant, Name, Error;
        public int? Id;
    }
    public sealed class StatusRead {
        public int ReportedChildren, ReturnedChildren, HResult;
        public string Text, Error;
        public StatusChild[] Children;
    }
    [StructLayout(LayoutKind.Sequential)] struct GuiInfo {
        public uint Size, Flags;
        public IntPtr Active, Focus, Capture, MenuOwner, MoveSize, Caret;
        public Rect Bounds;
    }
    [DllImport("user32.dll")] static extern bool EnumWindows(Callback callback, IntPtr parameter);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr window, Callback callback, IntPtr parameter);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr window, StringBuilder name, int capacity);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr window, int id);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr window);
    [DllImport("user32.dll")] public static extern IntPtr GetParent(IntPtr window);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr window);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int command);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Rect bounds);
    [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr window, int index);
    [DllImport("user32.dll")] static extern bool GetWindowPlacement(IntPtr window, ref Placement placement);
    [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr window, uint flags);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool GetMonitorInfoW(IntPtr monitor, ref MonitorInfo information);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll")] static extern uint GetSysColor(int index);
    [StructLayout(LayoutKind.Sequential)] struct HighContrast { public uint Size, Flags; public IntPtr Scheme; }
    [DllImport("user32.dll", EntryPoint="SystemParametersInfoW")] static extern bool Contrast(uint action, uint size, ref HighContrast contrast, uint flags);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr window, uint attribute, out int value, uint size);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref GuiInfo info);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr window, uint message, IntPtr wparam, IntPtr lparam);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr window, uint message, IntPtr wparam, IntPtr lparam, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr window, uint message, IntPtr wparam, StringBuilder text, uint flags, uint timeout, out IntPtr result);
    [DllImport("oleacc.dll")] static extern int AccessibleObjectFromWindow(IntPtr window, uint objectId, ref Guid interfaceId, [MarshalAs(UnmanagedType.Interface)] out UserBugsStatusHelp accessible);
    [DllImport("oleacc.dll")] static extern int AccessibleObjectFromWindow(IntPtr window, uint objectId, ref Guid interfaceId, [MarshalAs(UnmanagedType.Interface)] out UserBugsStatusNames accessible);
    [DllImport("oleacc.dll")] static extern int AccessibleChildren([MarshalAs(UnmanagedType.Interface)] UserBugsStatusNames container, int start, int count, [Out, MarshalAs(UnmanagedType.LPArray, SizeParamIndex=2)] object[] children, out int obtained);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);
    public static uint Owner(IntPtr window) { uint owner; GetWindowThreadProcessId(window,out owner); return owner; }
    static void Require(IntPtr window, uint process) {
        if (window == IntPtr.Zero || Owner(window) != process) throw new Exception("Owned test window retired");
    }
    public static string ClassName(IntPtr window) {
        var text = new StringBuilder(256); GetClassNameW(window,text,text.Capacity); return text.ToString();
    }
    public static IntPtr Find(uint process) {
        IntPtr found=IntPtr.Zero;
        EnumWindows((window,unused) => {
            if (Owner(window)==process && ClassName(window)=="NetMap.Window" && GetDlgItem(window,1001)!=IntPtr.Zero) { found=window; return false; }
            return true;
        },IntPtr.Zero);
        return found;
    }
    public static IntPtr Dialog(uint process, int child) {
        IntPtr found=IntPtr.Zero;
        EnumWindows((window,unused) => {
            if (Owner(window)==process && ClassName(window)=="#32770" && GetDlgItem(window,child)!=IntPtr.Zero) { found=window; return false; }
            return true;
        },IntPtr.Zero);
        return found;
    }
    public static IntPtr Child(IntPtr parent, uint process, int id) {
        Require(parent,process); IntPtr found=IntPtr.Zero;
        EnumChildWindows(parent,(window,unused) => {
            if (Owner(window)==process && GetDlgCtrlID(window)==id) { found=window; return false; }
            return true;
        },IntPtr.Zero);
        return found;
    }
    public static IntPtr ChildClass(IntPtr parent, uint process, string name) {
        Require(parent,process); IntPtr found=IntPtr.Zero;
        EnumChildWindows(parent,(window,unused) => {
            if (Owner(window)==process && ClassName(window)==name) { found=window; return false; }
            return true;
        },IntPtr.Zero);
        return found;
    }
    public static IntPtr Send(IntPtr window, uint process, uint message, long parameter=0, long data=0) {
        Require(window,process); IntPtr result;
        if (SendMessageTimeoutW(window,message,(IntPtr)parameter,(IntPtr)data,0x22,2000,out result)==IntPtr.Zero)
            throw new Exception("Owned numeric message exceeded two seconds");
        return result;
    }
    public static string ComboText(IntPtr window, uint process, int index) {
        Require(window,process); var text=new StringBuilder(4097); IntPtr result;
        // Standard CB_GETLBTEXT is below WM_USER and system-marshalled.
        if (SendMessageTimeoutW(window,0x148,(IntPtr)index,text,0x22,2000,out result)==IntPtr.Zero || result.ToInt64()<0)
            throw new Exception("Owned combo text read failed");
        return text.ToString();
    }
    public static void Post(IntPtr window, uint process, uint message, long parameter=0) {
        Require(window,process);
        if (!PostMessageW(window,message,(IntPtr)parameter,IntPtr.Zero)) throw new Exception("Owned queued message failed");
    }
    public static string Text(IntPtr window, uint process) {
        Require(window,process); var text=new StringBuilder(4097); IntPtr result;
        // WM_GETTEXT is system-marshalled; no control-private pointers cross processes.
        if (SendMessageTimeoutW(window,0x0d,(IntPtr)text.Capacity,text,0x22,2000,out result)==IntPtr.Zero)
            throw new Exception("Owned native text read exceeded two seconds");
        return text.ToString();
    }
    public static string Status(IntPtr window, uint process) {
        Require(window,process); var status=GetDlgItem(window,1001); Require(status,process);
        var read=System.Threading.Tasks.Task.Run(() => {
            var iid=typeof(UserBugsStatusHelp).GUID; UserBugsStatusHelp accessible;
            Marshal.ThrowExceptionForHR(AccessibleObjectFromWindow(status,0xfffffffc,ref iid,out accessible));
            try { return accessible[0] ?? ""; } finally { Marshal.ReleaseComObject(accessible); }
        });
        if (!read.Wait(2000)) throw new Exception("Owned accessible status read exceeded two seconds");
        return read.GetAwaiter().GetResult();
    }
    public static IntPtr Focus(IntPtr window, uint process) {
        Require(window,process); uint unused; uint thread=GetWindowThreadProcessId(window,out unused);
        var info=new GuiInfo { Size=(uint)Marshal.SizeOf(typeof(GuiInfo)) };
        if (!GetGUIThreadInfo(thread,ref info)) throw new Exception("Owned focus query failed");
        return info.Focus;
    }
    public static StatusRead StatusParts(IntPtr window, uint process) {
        Require(window,process); var status=GetDlgItem(window,1001); Require(status,process);
        var read=System.Threading.Tasks.Task.Run(() => {
            var result=new StatusRead(); UserBugsStatusNames accessible=null;
            var children=new System.Collections.Generic.List<StatusChild>();
            try {
                var iid=typeof(UserBugsStatusNames).GUID;
                Marshal.ThrowExceptionForHR(AccessibleObjectFromWindow(status,0xfffffffc,ref iid,out accessible));
                int count=accessible.ChildCount;
                result.ReportedChildren=count;
                if (count<0 || count>16) throw new Exception("Native status child bound exceeded");
                var variants=new object[count]; int obtained;
                result.HResult=AccessibleChildren(accessible,0,count,variants,out obtained);
                result.ReturnedChildren=obtained;
                Marshal.ThrowExceptionForHR(result.HResult);
                if (obtained<0 || obtained>count) throw new Exception("Native status returned an invalid child count");
                var text=new StringBuilder();
                for (int index=0;index<obtained;index++) {
                    var variant=variants[index];
                    var child=new StatusChild { Variant=variant==null ? "VT_EMPTY" : variant.GetType().FullName };
                    children.Add(child);
                    try {
                        if (variant is int || variant is uint || variant is short) {
                            child.Id=Convert.ToInt32(variant);
                            child.Name=accessible[child.Id.Value] ?? "";
                        } else {
                            var nested=variant as UserBugsStatusNames;
                            if (nested==null) throw new Exception("Native status child is neither a child ID nor IAccessible");
                            child.Name=nested[0] ?? "";
                        }
                        text.Append(child.Name).Append(" | ");
                    } catch (Exception error) { child.Error=error.ToString(); }
                    finally {
                        if (variant!=null && Marshal.IsComObject(variant) && !Object.ReferenceEquals(variant,accessible)) Marshal.ReleaseComObject(variant);
                    }
                }
                result.Text=text.ToString();
            } catch (Exception error) { result.Error=error.ToString(); }
            finally {
                result.Children=children.ToArray();
                if (accessible!=null) Marshal.ReleaseComObject(accessible);
            }
            return result;
        });
        if (!read.Wait(2000)) throw new Exception("Owned native status-part read exceeded two seconds");
        return read.GetAwaiter().GetResult();
    }
    public static bool Outside(IntPtr window, uint process) {
        Require(window,process); Rect bounds;
        return GetWindowRect(window,out bounds) && bounds.Right<=GetSystemMetrics(76)-32;
    }
    public static void StageOutside(IntPtr window, uint process) {
        Require(window,process);
        if (IsWindowVisible(window)) throw new Exception("Owned window must still be hidden before staging");
        MoveOutside(window,process);
    }
    public static void MoveOutside(IntPtr window, uint process) {
        Require(window,process); Rect bounds;
        if (!GetWindowRect(window,out bounds)) throw new Exception("Owned window bounds unavailable");
        int width=checked(bounds.Right-bounds.Left);
        if (width<=0 || !SetWindowPos(window,IntPtr.Zero,checked(GetSystemMetrics(76)-width-32),GetSystemMetrics(77),0,0,0x15) || !Outside(window,process))
            throw new Exception("Owned offscreen placement failed");
    }
    public static int[] Size(IntPtr window, uint process) {
        Require(window,process); Rect bounds;
        if (!GetWindowRect(window,out bounds)) throw new Exception("Owned snapshot bounds unavailable");
        return new int[] { bounds.Right-bounds.Left, bounds.Bottom-bounds.Top };
    }
    public static int[] Theme(IntPtr window, uint process) {
        Require(window,process); var table=GetDlgItem(window,1004); Require(table,process);
        int dark; int result=DwmGetWindowAttribute(window,20,out dark,4);
        var contrast=new HighContrast { Size=(uint)Marshal.SizeOf(typeof(HighContrast)) };
        bool high=Contrast(0x42,contrast.Size,ref contrast,0) && (contrast.Flags&1)!=0;
        return new int[] { Send(table,process,0x1000).ToInt32(), Send(table,process,0x1025).ToInt32(), Send(table,process,0x1023).ToInt32(), result<0 ? -1 : dark, high ? 1 : 0, (int)GetSysColor(5), (int)GetSysColor(8) };
    }
    public static NativeWindowState WindowState(IntPtr window, uint process) {
        Require(window,process);
        var placement=new Placement { Length=(uint)Marshal.SizeOf(typeof(Placement)) };
        var monitor=new MonitorInfo { Size=(uint)Marshal.SizeOf(typeof(MonitorInfo)) };
        Rect bounds;
        if (!GetWindowRect(window,out bounds) || !GetWindowPlacement(window,ref placement) || !GetMonitorInfoW(MonitorFromWindow(window,2),ref monitor))
            throw new Exception("Owned native window-state query failed");
        return new NativeWindowState { Style=GetWindowLongW(window,-16), ExtendedStyle=GetWindowLongW(window,-20), Visible=IsWindowVisible(window), Placement=placement, Bounds=bounds, Monitor=monitor.Monitor };
    }
    public static bool DownloadReady(IntPtr window, uint process) {
        Require(window,process); var settings=Dialog(process,1100);
        if (settings==IntPtr.Zero) throw new Exception("Owned Settings dialog missing");
        var download=Child(settings,process,1139);
        return download!=IntPtr.Zero && IsWindowEnabled(download);
    }
}
'@

$app = $null
$window = [IntPtr]::Zero
$savedData = $env:LOCALAPPDATA
$listener = $null
$sockets = [Collections.Generic.List[Net.Sockets.TcpClient]]::new()
$settingsWindow = [IntPtr]::Zero
$excludedWindow = [IntPtr]::Zero
$result = [ordered]@{
    Passed = $false
    StartedUtc = [DateTime]::UtcNow.ToString('o')
    ExecutableSHA256 = (Get-FileHash -LiteralPath $Executable).Hash
    Checks = @()
    Scope = if ($SettingsOnly) { 'Settings-only native controls, draft/persistence, resource status and offscreen PrintWindow snapshot after staging the initialized production main window. No Host, city, F11 or maximize acceptance.' } else { 'Offscreen production HWND/text/visibility/focus checks and owned loopback traffic. F11 roundtrip runs only while main is hidden with a saved SW_HIDE placement. City transfer uses the public download service. No physical pixels/input, UAC, visible fullscreen/maximize execution or Settings visual acceptance.' }
    SettingsRequested = [bool]$Settings
    HostScope = if ($SettingsOnly) { 'Skipped by -SettingsOnly; no Host mode, keyboard, HUD, F11, maximize or city acceptance is claimed.' } else { 'Native Host controls, posted mode/selection keys, HUD lifetime with live loopback publications and hidden-only F11 when safe.' }
    SettingsScope = 'Opt-in native dialogs may appear briefly before offscreen staging. Native combo/checkbox/menu/draft/persistence checks and PrintWindow snapshot; no physical input or Windows screen saver action.'
    CityScope = if ($SettingsOnly) { 'Skipped by -SettingsOnly; earlier city results remain independent evidence.' } elseif ($SkipCity) { 'Skipped by -SkipCity; no download, cancellation or retry acceptance in this run. Earlier retry failures remain independent evidence.' } else { 'Public city transfer, native progress/Cancel and two cancellation/retry attempts.' }
}
function Wait-Until([scriptblock] $Condition, [string] $Failure, [int] $Seconds = 15) {
    $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
    do {
        if ($null -ne $app -and $app.HasExited) { throw 'Owned app exited during the journey.' }
        if ($window -ne [IntPtr]::Zero -and [UserBugsProof]::IsWindowVisible($window) -and -not [UserBugsProof]::Outside($window,$app.Id)) { throw 'Owned app left its offscreen position.' }
        if (& $Condition) { return }
        Start-Sleep -Milliseconds 50
    } while ([DateTime]::UtcNow -lt $deadline)
    throw $Failure
}
function Command([int] $Id) { [UserBugsProof]::Send($window,$app.Id,0x111,$Id) | Out-Null }
function Add-Connection {
    $accept = $listener.AcceptTcpClientAsync()
    $client = [Net.Sockets.TcpClient]::new([Net.Sockets.AddressFamily]::InterNetwork)
    $sockets.Add($client)
    if (-not $client.ConnectAsync([Net.IPAddress]::Loopback,$listener.LocalEndpoint.Port).Wait(2000) -or -not $accept.Wait(2000)) { throw 'Owned loopback connect timed out.' }
    $sockets.Add($accept.Result)
}
function Cancel-Download([string] $Name) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $cancelTarget = if ($settingsWindow -ne [IntPtr]::Zero -and [UserBugsProof]::Owner($settingsWindow) -eq $app.Id) { [UserBugsProof]::Child($settingsWindow,$app.Id,1140) } else { $cancel }
    [UserBugsProof]::Send($cancelTarget,$app.Id,0xf5) | Out-Null
    # Flush the same production Host refresh before observing cancellation.
    [UserBugsProof]::Send($window,$app.Id,0x8002) | Out-Null
    $status = [UserBugsProof]::Status($window,$app.Id)
    $ready = [UserBugsProof]::DownloadReady($window,$app.Id)
    if ($status -notmatch 'Cancelling' -and -not $ready) { throw 'Cancel did not immediately enter Cancelling or finish cleanup.' }
    Wait-Until { -not [UserBugsProof]::IsWindowVisible($cancel) } 'Cancel remained actionable after cancellation.' 1
    $responseMilliseconds = $timer.ElapsedMilliseconds
    Wait-Until { [UserBugsProof]::DownloadReady($window,$app.Id) -and -not [UserBugsProof]::IsWindowVisible($progress) } 'Cancelled download did not cleanly become retryable.' 10
    $result[$Name] = @{ ImmediateStatus=$status; CancellingObserved=($status -match 'Cancelling'); ResponseMilliseconds=$responseMilliseconds; RetryReadyMilliseconds=$timer.ElapsedMilliseconds }
}
function Check-HiddenFullscreen {
    $before = [UserBugsProof]::WindowState($window,$app.Id)
    if ($before.Visible) { throw 'Hidden fullscreen check requires the still-hidden startup window.' }
    if (($before.Style -band 0x00cf0000) -ne 0x00cf0000) { throw 'Hidden fullscreen check requires ordinary window chrome before entry.' }
    if ($before.Placement.ShowCmd -ne 0) {
        $result.HiddenFullscreen = @{ Outcome='Unverified'; Reason='Native saved placement does not use SW_HIDE; restoring it could show the window. No F11 was posted.'; Before=$before }
        return
    }
    $placement = $before.Placement | ConvertTo-Json -Depth 4 -Compress
    $geometry = $before.Bounds | ConvertTo-Json -Compress
    [UserBugsProof]::Post($window,$app.Id,0x100,0x7a)
    Wait-Until {
        $state = [UserBugsProof]::WindowState($window,$app.Id)
        if ($state.Visible) { throw 'F11 unexpectedly showed the hidden window; visible retry is prohibited.' }
        ($state.Style -band 0x00cf0000) -eq 0 -and ($state.Bounds | ConvertTo-Json -Compress) -ceq ($before.Monitor | ConvertTo-Json -Compress)
    } 'Queued F11 did not remove ordinary chrome from the hidden HWND.' 3
    $during = [UserBugsProof]::WindowState($window,$app.Id)
    if ($during.Visible -or ($during.Bounds | ConvertTo-Json -Compress) -cne ($before.Monitor | ConvertTo-Json -Compress) -or [UserBugsProof]::Find($app.Id) -ne $window) { throw 'Hidden F11 did not retain its HWND and fill the original monitor bounds.' }
    [UserBugsProof]::Post($window,$app.Id,0x100,0x7a)
    Wait-Until {
        $state = [UserBugsProof]::WindowState($window,$app.Id)
        if ($state.Visible) { throw 'F11 restore unexpectedly showed the hidden window; visible retry is prohibited.' }
        $state.Style -eq $before.Style -and $state.ExtendedStyle -eq $before.ExtendedStyle -and
            ($state.Placement | ConvertTo-Json -Depth 4 -Compress) -ceq $placement -and
            ($state.Bounds | ConvertTo-Json -Compress) -ceq $geometry
    } 'Queued F11 did not restore the hidden HWND chrome.' 3
    $after = [UserBugsProof]::WindowState($window,$app.Id)
    if ($after.Visible -or ($after.Placement | ConvertTo-Json -Depth 4 -Compress) -cne $placement -or ($after.Bounds | ConvertTo-Json -Compress) -cne $geometry -or [UserBugsProof]::Find($app.Id) -ne $window) { throw 'Hidden F11 did not restore exact native placement, geometry and HWND.' }
    $result.HiddenFullscreen = @{ Outcome='Passed'; Before=$before; During=$during; After=$after }
    $result.Checks += 'Hidden F11 roundtrip preserves hidden flag/HWND and restores exact chrome, placement and geometry after filling monitor bounds.'
}
function Open-Settings {
    [UserBugsProof]::Post($window,$app.Id,0x111,107)
    Wait-Until {
        $script:settingsWindow = [UserBugsProof]::Dialog($app.Id,1100)
        $settingsWindow -ne [IntPtr]::Zero
    } 'Owned Settings dialog did not open.'
    Wait-Until {
        $theme = [UserBugsProof]::Child($settingsWindow,$app.Id,1119)
        $theme -ne [IntPtr]::Zero -and [UserBugsProof]::IsWindowEnabled($theme) -and
            [UserBugsProof]::Focus($settingsWindow,$app.Id) -eq [UserBugsProof]::GetDlgItem($settingsWindow,1102)
    } 'Settings Map page did not become editable with native category focus.'
    [UserBugsProof]::MoveOutside($settingsWindow,$app.Id)
    $settingsWindow
}
function Close-Settings {
    [UserBugsProof]::Post($settingsWindow,$app.Id,0x111,2)
    Wait-Until { [UserBugsProof]::Owner($settingsWindow) -ne $app.Id } 'Owned Settings did not close.'
}
function Start-CityDownload {
    if ($settingsWindow -eq [IntPtr]::Zero -or [UserBugsProof]::Owner($settingsWindow) -ne $app.Id) {
        Open-Settings | Out-Null
        [UserBugsProof]::Post($settingsWindow,$app.Id,0x111,1117)
    }
    Wait-Until { [UserBugsProof]::DownloadReady($window,$app.Id) } 'City action in Settings did not become available.'
    $download = [UserBugsProof]::Child($settingsWindow,$app.Id,1139)
    [UserBugsProof]::Send($download,$app.Id,0xf5) | Out-Null
}
function Select-Setting([int] $Id, [int] $Index) {
    $combo = [UserBugsProof]::Child($settingsWindow,$app.Id,$Id)
    if ([UserBugsProof]::Send($combo,$app.Id,0x14e,$Index).ToInt64() -ne $Index) { throw 'Native combo rejected selection.' }
    [UserBugsProof]::Send([UserBugsProof]::GetParent($combo),$app.Id,0x111,(0x10000 -bor $Id),$combo.ToInt64()) | Out-Null
}
function Apply-Settings([scriptblock] $Persisted) {
    $apply = [UserBugsProof]::Child($settingsWindow,$app.Id,1105)
    if ([UserBugsProof]::IsWindowEnabled($apply)) { [UserBugsProof]::Send($apply,$app.Id,0xf5) | Out-Null }
    Wait-Until {
        [UserBugsProof]::IsWindowEnabled([UserBugsProof]::Child($settingsWindow,$app.Id,1)) -and (& $Persisted)
    } 'Settings Apply did not persist the requested draft.'
}
function Select-Category([int] $Index, [int] $ExpectedControl) {
    $categories = [UserBugsProof]::Child($settingsWindow,$app.Id,1102)
    [UserBugsProof]::Send($settingsWindow,$app.Id,0x28,$categories.ToInt64(),1) | Out-Null
    Wait-Until { [UserBugsProof]::Focus($settingsWindow,$app.Id) -eq $categories } 'Native Settings category focus failed.'
    [UserBugsProof]::Post($categories,$app.Id,0x100,0x24)
    for ($step = 0; $step -lt $Index; $step++) { [UserBugsProof]::Post($categories,$app.Id,0x100,0x28) }
    Wait-Until {
        $control = [UserBugsProof]::Child($settingsWindow,$app.Id,$ExpectedControl)
        $control -ne [IntPtr]::Zero -and [UserBugsProof]::IsWindowVisible($control) -and
            [UserBugsProof]::Focus($settingsWindow,$app.Id) -eq $categories
    } 'Queued category navigation did not show the expected Settings page with native category focus.'
}
function Open-FilteredSoftware {
    [UserBugsProof]::Post($settingsWindow,$app.Id,0x111,1127)
    Wait-Until {
        $script:excludedWindow = [UserBugsProof]::Dialog($app.Id,1170)
        $excludedWindow -ne [IntPtr]::Zero -and
            [UserBugsProof]::Focus($excludedWindow,$app.Id) -eq [UserBugsProof]::GetDlgItem($excludedWindow,1170)
    } 'Owned Filtered software dialog did not open with native list focus.'
    [UserBugsProof]::MoveOutside($excludedWindow,$app.Id)
    if ([UserBugsProof]::Text($excludedWindow,$app.Id) -ne 'Filtered software') { throw 'Filtered software native dialog title missing.' }
    $excludedWindow
}
function Close-FilteredSoftware {
    [UserBugsProof]::Send([UserBugsProof]::GetDlgItem($excludedWindow,1),$app.Id,0xf5) | Out-Null
    Wait-Until { [UserBugsProof]::Owner($excludedWindow) -ne $app.Id } 'Filtered software Close did not return to the draft.'
}
function Save-SettingsSnapshot {
    Add-Type -AssemblyName System.Drawing
    if (-not [UserBugsProof]::Outside($settingsWindow,$app.Id)) { throw 'Settings snapshot requires the owned offscreen dialog.' }
    [UserBugsProof]::Send($settingsWindow,$app.Id,0) | Out-Null
    $size = [UserBugsProof]::Size($settingsWindow,$app.Id)
    if ($size[0] -le 0 -or $size[1] -le 0 -or $size[0] -gt 4096 -or $size[1] -gt 4096) { throw 'Owned Settings snapshot dimensions exceed the bound.' }
    $bitmap = [Drawing.Bitmap]::new($size[0],$size[1])
    try {
        $graphics = [Drawing.Graphics]::FromImage($bitmap)
        try {
            $dc = $graphics.GetHdc()
            try { if (-not [UserBugsProof]::PrintWindow($settingsWindow,$dc,0)) { throw 'Owned Settings PrintWindow failed.' } }
            finally { $graphics.ReleaseHdc($dc) }
        } finally { $graphics.Dispose() }
        $bitmap.Save((Join-Path $EvidenceDirectory 'settings-screensaver.png'),[Drawing.Imaging.ImageFormat]::Png)
    } finally { $bitmap.Dispose() }
    $result.SettingsScreenSaver = 'settings-screensaver.png; PrintWindow output, not physical scanout.'
}
function Check-ButtonHeights([IntPtr] $Dialog, [int[]] $Ids) {
    $expected = ([UserBugsProof]::Size([UserBugsProof]::GetDlgItem($settingsWindow,1),$app.Id))[1]
    foreach ($id in $Ids) {
        $button = [UserBugsProof]::Child($Dialog,$app.Id,$id)
        $actual = ([UserBugsProof]::Size($button,$app.Id))[1]
        if ($actual -ne $expected) { throw "Native button $id height $actual differs from shell button height $expected." }
    }
}
function Check-Settings {
    $null = Open-Settings
    Check-ButtonHeights $settingsWindow @(1117,1106,1104,1,2,1105)
    $theme = [UserBugsProof]::Child($settingsWindow,$app.Id,1119)
    $speeds = [UserBugsProof]::Child($settingsWindow,$app.Id,1115)
    if ([UserBugsProof]::Send($theme,$app.Id,0x146).ToInt64() -ne 3 -or [UserBugsProof]::Send($speeds,$app.Id,0x146).ToInt64() -ne 4) { throw 'Theme/Speeds native choice counts are incorrect.' }
    $result.ThemeChoices = @(0..2 | ForEach-Object { [UserBugsProof]::ComboText($theme,$app.Id,$_) })
    $result.SpeedChoices = @(0..3 | ForEach-Object { [UserBugsProof]::ComboText($speeds,$app.Id,$_) })
    if (($result.ThemeChoices -join '|') -ne 'Windows default|Light|Dark' -or ($result.SpeedChoices -join '|') -ne 'Top-left|Top-right|Bottom-left|Bottom-right') { throw 'Theme/Speeds native choices are not the expected complete set.' }
    $preferences = Join-Path $profileDirectory 'preferences.txt'
    $themes = @('system','light','dark')
    $result.NativeThemes = @()
    for ($choice = 0; $choice -lt $themes.Count; $choice++) {
        Select-Setting 1119 $choice
        Apply-Settings { (Get-Content -LiteralPath $preferences) -contains "theme=$($themes[$choice])" }
        Wait-Until {
            $read = [UserBugsProof]::Theme($window,$app.Id)
            $background = if ($read[4]) { $read[5] } elseif ($choice -eq 1) { 0xffffff } else { 0x2c2c2c }
            $foreground = if ($read[4]) { $read[6] } elseif ($choice -eq 1) { 0 } else { 0xffffff }
            $choice -eq 0 -or ($read[0] -eq $background -and $read[1] -eq $background -and $read[2] -eq $foreground -and $read[3] -eq [int]($choice -eq 2 -and -not $read[4]))
        } 'Theme preference did not reach native ListView colors and title-bar attribute.'
        $read = [UserBugsProof]::Theme($window,$app.Id)
        $result.NativeThemes += @{ Preference=$themes[$choice]; Background=$read[0]; TextBackground=$read[1]; Foreground=$read[2]; DarkTitleBar=$read[3]; HighContrast=[bool]$read[4] }
    }
    $corners = @('top-left','top-right','bottom-left','bottom-right')
    for ($choice = 0; $choice -lt $corners.Count; $choice++) {
        Select-Setting 1115 $choice
        Apply-Settings { (Get-Content -LiteralPath $preferences) -contains "speeds=$($corners[$choice])" }
    }
    foreach ($id in 1181,1182) {
        $check = [UserBugsProof]::Child($settingsWindow,$app.Id,$id)
        if ([UserBugsProof]::Send($check,$app.Id,0xf0).ToInt64() -ne 0) { throw 'Isolated resource status checkboxes did not start unchecked.' }
        [UserBugsProof]::Send($check,$app.Id,0xf5) | Out-Null
    }
    Apply-Settings {
        $lines = @(Get-Content -LiteralPath $preferences)
        $lines -contains 'show_memory=true' -and $lines -contains 'show_cpu=true'
    }
    Wait-Until {
        $result.ResourceStatusRead = [UserBugsProof]::StatusParts($window,$app.Id)
        $result.ResourceStatusParts = $result.ResourceStatusRead.Text
        $result.ResourceStatusParts -match 'Mem\s+[0-9.]+ MiB' -and $result.ResourceStatusParts -match 'CPU\s+[0-9.]+%'
    } 'Enabled resource readings did not appear as native status parts.'
    Close-Settings
    $null = Open-Settings
    foreach ($pair in @(@(1119,2),@(1115,3))) {
        if ([UserBugsProof]::Send([UserBugsProof]::Child($settingsWindow,$app.Id,$pair[0]),$app.Id,0x147).ToInt64() -ne $pair[1]) { throw 'Theme/Speeds selection did not survive reopening Settings.' }
    }
    foreach ($id in 1181,1182) {
        if ([UserBugsProof]::Send([UserBugsProof]::Child($settingsWindow,$app.Id,$id),$app.Id,0xf0).ToInt64() -ne 1) { throw 'Resource status preference did not survive reopening Settings.' }
    }
    $result.Checks += 'Settings Theme and four Speeds choices Apply/persist; memory/CPU appear as native status readings and reopen checked.'
    Select-Category 1 1127
    Check-ButtonHeights $settingsWindow @(1127)
    $null = Open-FilteredSoftware
    Check-ButtonHeights $excludedWindow @(1171,1172,1)
    $list = [UserBugsProof]::GetDlgItem($excludedWindow,1170)
    if ([UserBugsProof]::Send($list,$app.Id,0x1004).ToInt64() -ne 1) { throw 'Preseeded inactive software path missing from the native filter list.' }
    Wait-Until { [UserBugsProof]::Focus($excludedWindow,$app.Id) -eq $list } 'Filtered software did not focus its native list.'
    [UserBugsProof]::Post($list,$app.Id,0x100,0x24)
    $restore = [UserBugsProof]::GetDlgItem($excludedWindow,1171)
    Wait-Until { [UserBugsProof]::IsWindowEnabled($restore) -and [UserBugsProof]::Send($list,$app.Id,0x1032).ToInt64() -eq 1 -and [UserBugsProof]::Focus($excludedWindow,$app.Id) -eq $list } 'Queued Home did not select a focused filtered-software row and enable Restore selected.'
    [UserBugsProof]::Send($restore,$app.Id,0xf5) | Out-Null
    Wait-Until { [UserBugsProof]::Send($list,$app.Id,0x1004).ToInt64() -eq 0 } 'Restore selected did not remove the excluded path from the native draft list.'
    Close-FilteredSoftware
    Apply-Settings { -not ((Get-Content -LiteralPath $preferences) -contains 'excluded=C:\Apps\example.exe') }
    Close-Settings
    $null = Open-Settings
    Select-Category 1 1127
    $null = Open-FilteredSoftware
    if ([UserBugsProof]::Send([UserBugsProof]::GetDlgItem($excludedWindow,1170),$app.Id,0x1004).ToInt64() -ne 0) { throw 'Restored software path returned after reopening Settings.' }
    Close-FilteredSoftware
    $result.Checks += 'Native Filtered software restores the isolated inactive path through parent Apply and remains empty after reopening.'
    Select-Category 4 1160
    Check-ButtonHeights $settingsWindow @(1161,1162,1163)
    foreach ($id in 1161,1162,1163) {
        $button = [UserBugsProof]::Child($settingsWindow,$app.Id,$id)
        if (-not [UserBugsProof]::IsWindowVisible($button) -or [UserBugsProof]::ClassName($button) -ne 'Button') { throw 'Screen saver page lacks its native action buttons.' }
    }
    Save-SettingsSnapshot
    Close-Settings
}
try {
    $env:LOCALAPPDATA = $EvidenceDirectory
    if (-not $SettingsOnly) {
        $listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
        $listener.Start()
        Add-Connection
    }
    $app = Start-Process -FilePath $Executable -WindowStyle Hidden -PassThru
    $result.ProcessId = $app.Id
    Wait-Until {
        $script:window = [UserBugsProof]::Find($app.Id)
        $window -ne [IntPtr]::Zero -and [UserBugsProof]::Status($window,$app.Id) -match 'location is set to 0, 0'
    } 'Owned app did not load the isolated manual-origin profile.'
    [UserBugsProof]::Send($window,$app.Id,0x8002) | Out-Null
    if (-not $SettingsOnly) { Check-HiddenFullscreen }
    [UserBugsProof]::StageOutside($window,$app.Id)
    [UserBugsProof]::ShowWindow($window,4) | Out-Null
    if (-not [UserBugsProof]::Outside($window,$app.Id)) { throw 'Owned window staging was lost.' }
    if (-not $SettingsOnly) {
        $map = [UserBugsProof]::GetDlgItem($window,1000)
        $table = [UserBugsProof]::GetDlgItem($window,1004)
        $fit = [UserBugsProof]::GetDlgItem($window,1002)
        $zoom = [UserBugsProof]::GetDlgItem($window,1003)
        $filter = [UserBugsProof]::GetDlgItem($window,1005)
        $maximize = [UserBugsProof]::GetDlgItem($window,1006)
        $cancel = [UserBugsProof]::GetDlgItem($window,106)
        $progress = [UserBugsProof]::ChildClass($window,$app.Id,'msctls_progress32')
        foreach ($control in @($map,$table,$fit,$zoom,$filter,$maximize,$cancel,$progress)) {
            if ($control -eq [IntPtr]::Zero -or [UserBugsProof]::Owner($control) -ne $app.Id) { throw 'Required native control missing.' }
        }
        if ([UserBugsProof]::ClassName($maximize) -ne 'Button' -or [UserBugsProof]::Text($maximize,$app.Id) -ne 'Maximize') { throw 'Native maximize button missing its label.' }
        $result.Checks += 'Owned native filter, maximize, progress and Cancel controls exist.'

        Command 114
        Wait-Until { [UserBugsProof]::IsWindowVisible($table) -and [UserBugsProof]::Focus($window,$app.Id) -eq $table } 'Table command did not establish native keyboard focus.'
        [UserBugsProof]::Post($table,$app.Id,0x100,0x71)
        Wait-Until { [UserBugsProof]::IsWindowVisible($map) -and -not [UserBugsProof]::IsWindowVisible($table) -and [UserBugsProof]::Focus($window,$app.Id) -eq $map } 'Queued F2 did not switch to and focus Map.'
        [UserBugsProof]::Post($map,$app.Id,0x100,0x72)
        Wait-Until {
            $result.F3State = @{
                MapVisible=[UserBugsProof]::IsWindowVisible($map)
                TableVisible=[UserBugsProof]::IsWindowVisible($table)
                FilterVisible=[UserBugsProof]::IsWindowVisible($filter)
                FilterCaption=[UserBugsProof]::Text($filter,$app.Id)
                Focus=[UserBugsProof]::Focus($window,$app.Id).ToInt64()
            }
            $result.F3State.MapVisible -and $result.F3State.TableVisible -and
                $result.F3State.FilterVisible -and $result.F3State.FilterCaption -eq 'All connections' -and
                $result.F3State.Focus -eq $map.ToInt64()
        } 'Queued F3 did not show Both with the unfiltered caption and Map focus; inspect F3State.'
        [UserBugsProof]::Post($map,$app.Id,0x100,0x73)
        Wait-Until { -not [UserBugsProof]::IsWindowVisible($map) -and [UserBugsProof]::IsWindowVisible($table) -and [UserBugsProof]::Focus($window,$app.Id) -eq $table } 'Queued F4 did not switch to and focus the native table.'
        Wait-Until { [UserBugsProof]::Send($table,$app.Id,0x1004).ToInt64() -gt 0 } 'Owned loopback observations did not reach the native table.'
        [UserBugsProof]::Post($table,$app.Id,0x100,0x24)
        Wait-Until { [UserBugsProof]::Send($table,$app.Id,0x1032).ToInt64() -eq 1 -and [UserBugsProof]::Focus($window,$app.Id) -eq $table } 'Queued Home did not select a focused native row.'
        [UserBugsProof]::Post($table,$app.Id,0x100,0x1b)
        Wait-Until { [UserBugsProof]::Send($table,$app.Id,0x1032).ToInt64() -eq 0 -and [UserBugsProof]::IsWindowVisible($table) -and [UserBugsProof]::Focus($window,$app.Id) -eq $table } 'First Escape did not clear the row while retaining Table and focus.'
        [UserBugsProof]::Post($table,$app.Id,0x100,0x1b)
        Wait-Until { [UserBugsProof]::IsWindowVisible($map) -and -not [UserBugsProof]::IsWindowVisible($table) -and [UserBugsProof]::Focus($window,$app.Id) -eq $map } 'Second Escape did not return to and focus Map.'
        $result.Checks += 'Queued F2/F3/F4 preserve expected mode/focus; first Escape clears a row and second closes Table.'

        Command 104
        $baseline = [UserBugsProof]::Send($table,$app.Id,0x1004).ToInt64()
        Command 102
        Wait-Until { [UserBugsProof]::IsWindowVisible($fit) -and [UserBugsProof]::IsWindowVisible($zoom) } 'Zoom did not reveal the native HUD.'
        $timer = [Diagnostics.Stopwatch]::StartNew()
        $nextConnection = 0
        while ($timer.ElapsedMilliseconds -lt 3400) {
            if ($nextConnection -lt 4 -and $timer.ElapsedMilliseconds -ge $nextConnection*500) { Add-Connection; $nextConnection++ }
            if (-not [UserBugsProof]::IsWindowVisible($fit) -and -not $result.Contains('HudHiddenMilliseconds')) { $result.HudHiddenMilliseconds = $timer.ElapsedMilliseconds }
            if ([UserBugsProof]::Send($table,$app.Id,0x1004).ToInt64() -ne $baseline -and -not $result.Contains('FeedChangedMilliseconds')) { $result.FeedChangedMilliseconds = $timer.ElapsedMilliseconds }
            if (-not [UserBugsProof]::Outside($window,$app.Id)) { throw 'HUD journey moved the owned window onscreen.' }
            Start-Sleep -Milliseconds 50
        }
        if ([UserBugsProof]::IsWindowVisible($fit) -or [UserBugsProof]::IsWindowVisible($zoom) -or -not $result.Contains('HudHiddenMilliseconds') -or $result.HudHiddenMilliseconds -gt 3300) { throw 'HUD did not expire after three seconds (300 ms observation tolerance).' }
        if (-not $result.Contains('FeedChangedMilliseconds')) { throw 'Live loopback publication did not change the table during the HUD hold.' }
        if ([UserBugsProof]::IsWindowVisible($maximize)) { throw 'Maximize did not expire with the HUD.' }
        $result.Checks += 'Zoom/Fit and Maximize expire across live observation updates.'

        if (-not $SkipCity) {
            Start-CityDownload
            Wait-Until { [UserBugsProof]::IsWindowVisible($progress) -and [UserBugsProof]::IsWindowVisible($cancel) -and [UserBugsProof]::IsWindowEnabled($cancel) } 'City download did not show native progress and Cancel; inspect network/status evidence.' 5
            Cancel-Download 'FirstCancellation'
            Start-CityDownload
            Wait-Until { [UserBugsProof]::IsWindowVisible($progress) -and [UserBugsProof]::IsWindowVisible($cancel) } 'Clean retry did not show a new native operation.' 5
            Cancel-Download 'RetryCancellation'
            $partials = @(Get-ChildItem -LiteralPath $profileDirectory -File | Where-Object { $_.Name -like '*.gz.part' -or $_.Name -like '*.mmdb.tmp' })
            if ($partials.Count -ne 0) { throw 'Cancellation left city archive/database candidates in the isolated profile.' }
            $result.Checks += 'City command shows native progress and Cancel; cancellation becomes immediately non-actionable and cleanly retryable twice.'
            Close-Settings
        }
    }
    if ($Settings) { Check-Settings }
    $result.Passed = $true
} catch {
    $result.Error = $_.Exception.ToString()
    throw
} finally {
    if ($null -ne $app -and -not $app.HasExited) {
        foreach ($dialog in @($excludedWindow,$settingsWindow)) {
            if ($dialog -ne [IntPtr]::Zero -and [UserBugsProof]::Owner($dialog) -eq $app.Id) { [UserBugsProof]::Post($dialog,$app.Id,0x10) }
        }
    }
    if ($null -ne $app -and -not $app.HasExited) {
        try {
            if ($window -eq [IntPtr]::Zero -or [UserBugsProof]::Owner($window) -ne $app.Id) { $window=[UserBugsProof]::Find($app.Id) }
            if ($window -ne [IntPtr]::Zero -and [UserBugsProof]::Owner($window) -eq $app.Id) {
                try { $result.FinalStatus = [UserBugsProof]::Status($window,$app.Id) } catch { $result.StatusReadError = $_.Exception.ToString() }
                [UserBugsProof]::Post($window,$app.Id,0x111,101)
            }
        } catch { $result.CleanupError=$_.Exception.ToString() }
        if (-not $app.WaitForExit(8000)) { $result.Passed=$false; $result.CleanupFallback='Owned process killed after bounded Exit'; $app.Kill(); $app.WaitForExit(3000) | Out-Null }
    }
    if ($null -ne $app -and $app.HasExited) { $result.AppExitCode=$app.ExitCode; if ($app.ExitCode -ne 0) { $result.Passed=$false } }
    foreach ($socket in $sockets) { $socket.Dispose() }
    if ($null -ne $listener) { $listener.Stop() }
    $env:LOCALAPPDATA = $savedData
    $result.FinishedUtc = [DateTime]::UtcNow.ToString('o')
    $result | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $EvidenceDirectory 'result.json') -Encoding utf8NoBOM
}
if (-not $result.Passed) { throw 'Native user-bug journey did not complete cleanly; inspect result.json.' }
