<#
    Sets Deskslab up, tidies, undoes, updates and removes it, and checks every step.

    By default everything happens in a throwaway folder (DESKSLAB_SANDBOX), so it is safe on any PC:
        .\tests\end-to-end.ps1 -Exe target\release\Deskslab.exe

    With -Real it changes the PC it runs on: desktop, sign-in task, desktop picture. That is for a clean virtual
    machine, such as the ones GitHub Actions uses. -Pictures DIR also saves screenshots there.
#>
param(
    [Parameter(Mandatory)] [string] $Exe,
    [switch] $Real,
    [string] $Pictures
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
$script:failed = 0

function Check([string] $What, [bool] $Ok, $Detail = '') {
    if ($Ok) { Write-Host "  ok    $What" } else { $script:failed++; Write-Host "  FAIL  $What $Detail" }
}
# Not Start-Process -Wait: that would also wait for the side bar and wallpaper, which keep running.
function Run([string] $File, [string[]] $With) {
    $p = Start-Process -FilePath $File -ArgumentList $With -PassThru
    $null = $p.Handle
    if (-not $p.WaitForExit(120000)) { $p.Kill(); return 'timeout' }
    $p.ExitCode
}
function Until([scriptblock] $Condition, [int] $Seconds = 20) {
    for ($i = 0; $i -lt $Seconds * 4; $i++) { if (& $Condition) { return $true }; Start-Sleep -Milliseconds 250 }
    $false
}

if ($Real) {
    if (Get-Process Deskslab -ErrorAction SilentlyContinue) { throw 'Deskslab is already running on this PC.' }
    $desktop = [Environment]::GetFolderPath('Desktop')
    $local = $env:LOCALAPPDATA
    $install = "$local\Programs\Deskslab"; $data = "$local\Deskslab"
    $workspace = "$env:USERPROFILE\Workspace"
    $menu = [Environment]::GetFolderPath('Programs')
    $registry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion'
    if (Test-Path $workspace) { throw "$workspace already exists." }
    Add-Type -AssemblyName System.Drawing, System.Windows.Forms
    Remove-Item Env:DESKSLAB_SANDBOX -ErrorAction SilentlyContinue
} else {
    $root = Join-Path ([IO.Path]::GetTempPath()) "deskslab-e2e-$PID"
    $env:DESKSLAB_SANDBOX = $root
    $desktop = "$root\Desktop"; $install = "$root\Programs\Deskslab"; $data = "$root\Data\Deskslab"
    $workspace = "$root\Workspace"; $menu = "$root\Start Menu"
    $registry = 'HKCU:\Software\Deskslab-Sandbox\Microsoft\Windows\CurrentVersion'
    New-Item -ItemType Directory -Force $desktop | Out-Null
}
$installed = "$install\Deskslab.exe"
$log = "$data\deskslab.log"

Add-Type -Namespace E2e -Name Win -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string n);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfoW(int a, int b, System.Text.StringBuilder s, int f);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string n);
[DllImport("user32.dll")] public static extern int GetWindowLongW(IntPtr h, int i);
[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, int m, IntPtr w, IntPtr l);
[DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateFileW(string f, uint a, uint s, IntPtr p, uint d, uint g, IntPtr t);
[DllImport("kernel32.dll")] static extern bool SetFileInformationByHandle(IntPtr h, int c, long[] i, int n);
[DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
// made, read, written and renamed so many minutes ago
public static bool Age(string file, int minutes) {
    var h = CreateFileW(file, 0x100, 7, IntPtr.Zero, 3, 0x02000000, IntPtr.Zero);
    var t = System.DateTime.UtcNow.AddMinutes(-minutes).ToFileTimeUtc();
    var ok = SetFileInformationByHandle(h, 0, new long[] { t, t, t, t, 0 }, 40);
    CloseHandle(h);
    return ok;
}
'@
# [NullString]: a plain $null would arrive as an empty title and match nothing
function Find([string] $Class) { [E2e.Win]::FindWindowW($Class, [NullString]::Value) }
function Part([string] $Class) { (Find $Class) -ne [IntPtr]::Zero }
function Wallpaper { $s = [Text.StringBuilder]::new(520); $null = [E2e.Win]::SystemParametersInfoW(0x73, 520, $s, 0); "$s" }
# the desktop icons: 'shown', 'hidden', or nothing when Explorer is not there
function Icons {
    foreach ($class in 'Progman', 'WorkerW') {
        $top = [IntPtr]::Zero
        while (($top = [E2e.Win]::FindWindowExW([IntPtr]::Zero, $top, $class, [NullString]::Value)) -ne [IntPtr]::Zero) {
            $view = [E2e.Win]::FindWindowExW($top, [IntPtr]::Zero, 'SHELLDLL_DefView', [NullString]::Value)
            if ($view -eq [IntPtr]::Zero) { continue }
            $list = [E2e.Win]::FindWindowExW($view, [IntPtr]::Zero, 'SysListView32', [NullString]::Value)
            if ([E2e.Win]::GetWindowLongW($list, -16) -band 0x10000000) { return 'shown' } else { return 'hidden' }
        }
    }
}
function Picture([string] $Name) {
    if (-not $Pictures) { return }
    New-Item -ItemType Directory -Force $Pictures | Out-Null
    $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $i = [Drawing.Bitmap]::new($b.Width, $b.Height)
    $g = [Drawing.Graphics]::FromImage($i)
    $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
    $i.Save("$(Resolve-Path $Pictures)\$Name.png"); $g.Dispose(); $i.Dispose()
}

# ---- a desktop like anybody's
$files = [ordered] @{
    'Invoice March.pdf' = '02 Docs'; 'final..version.pdf' = '02 Docs'; 'Budget 2026.xlsx' = '02 Docs'; 'notes.txt' = '02 Docs'
    'holiday.jpg' = '03 Images'; 'clip.mp4' = '04 Media'; 'archive.zip' = '06 Installers'; 'AppSetup.exe' = '06 Installers'
}
$umlaut = -join [char[]] (0x4E, 0x6F, 0x74, 0x69, 0x7A, 0x20, 0xFC, 0x20, 0x65E5, 0x672C, 0x2E, 0x74, 0x78, 0x74) # "Notiz ü 日本.txt"
$files[$umlaut] = '02 Docs'
$n = 0
foreach ($f in $files.Keys) { $n++; [IO.File]::WriteAllText("$desktop\$f", "content $n of $f") }
New-Item -ItemType Directory -Force "$desktop\Trip photos", "$desktop\Constitutional\venv" | Out-Null
Set-Content "$desktop\Trip photos\a.jpg" 'a'; Set-Content "$desktop\Constitutional\ask.py" 'b'
Set-Content "$desktop\Constitutional\law.pdf" 'c'; Set-Content "$desktop\Some app.url" "[InternetShortcut]`r`nURL=https://example.com"
Set-Content "$desktop\portable.exe" 'not really'
New-Item -ItemType Directory -Force "$desktop\Thesis" | Out-Null; Set-Content "$desktop\Thesis\chapter..1.txt" 'd'
$link = (New-Object -ComObject WScript.Shell).CreateShortcut("$desktop\My thesis.lnk")
$link.TargetPath = "$desktop\Thesis"; $link.Save()
function Snapshot { Get-ChildItem $desktop -Recurse -File -Force | Sort-Object FullName | ForEach-Object { "$($_.FullName) $((Get-FileHash $_.FullName).Hash)" } }
$before = Snapshot
$oldPicture = Wallpaper
$settings = "$data\settings.ini"
function Setting([string] $Line) { (Get-Content $settings) -contains $Line }

Write-Host 'Setting up'
Check 'setup reports success' ((Run $Exe '--install', '--quiet') -eq 0)
Check 'the program is in place and identical' ((Test-Path $installed) -and (Get-FileHash $installed).Hash -eq (Get-FileHash $Exe).Hash)
foreach ($f in $files.Keys) {
    Check "moved: $f" ((Test-Path -LiteralPath "$workspace\$($files[$f])\$f") -and -not (Test-Path -LiteralPath "$desktop\$f"))
}
Check 'moved: a plain folder' (Test-Path "$workspace\05 Folders\Trip photos\a.jpg")
Check 'moved: a code project, whatever it is called' (Test-Path "$workspace\01 Projects\Constitutional\ask.py")
Check 'moved: an app shortcut' (Test-Path "$workspace\Shortcuts\Some app.url")
Check 'a program stays' (Test-Path "$desktop\portable.exe")
Check 'a folder that a shortcut points to stays' ((Test-Path "$desktop\Thesis") -and (Test-Path "$workspace\Shortcuts\My thesis.lnk"))
Check 'the legal texts are with it' (Test-Path "$install\Licence and legal.txt")
Check 'it is in the Start menu' (Test-Path "$menu\Deskslab.lnk")
$entry = Get-ItemProperty "$registry\Uninstall\Deskslab" -ErrorAction SilentlyContinue
Check 'the desktop icons are hidden, and that is remembered' (Setting 'icons=hidden')
Check 'it is under Installed apps' ($entry.UninstallString -eq "`"$installed`" --uninstall")

if ($Real) {
    Check 'the side bar runs' (Until { Part 'DeskslabSideBar' })
    Check 'the wallpaper runs' (Until { Part 'DeskslabWallpaperControl' })
    $task = Get-ScheduledTask Deskslab -ErrorAction SilentlyContinue
    Check 'it starts at sign-in, without raised rights' ($task.Principal.RunLevel -eq 'Limited' -and $task.Actions[0].Execute -eq $installed)
    Check 'the desktop picture is Deskslab''s' (Until { (Wallpaper).StartsWith($data) }) (Wallpaper)
    Check 'the desktop icons are out of sight' ((Icons) -eq 'hidden') (Icons)
    [IO.File]::WriteAllText("$desktop\just made.txt", 'x')
    Check 'something new gets a dot' (Until { (Get-Content "$data\new.txt" -ErrorAction SilentlyContinue) -contains "$desktop\just made.txt" })
    Remove-Item "$desktop\just made.txt"
    $net = Get-NetTCPConnection -OwningProcess (Get-Process Deskslab).Id -ErrorAction SilentlyContinue
    Check 'no network connections: nobody has switched the update notice on' (-not $net)
    (New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2
    Picture 'desktop'
    $null = [E2e.Win]::SetProcessDPIAware(); $null = [E2e.Win]::SetCursorPos(400, 400); Start-Sleep 1
    $h = [Windows.Forms.Screen]::PrimaryScreen.Bounds.Height
    1..12 | ForEach-Object { $null = [E2e.Win]::SetCursorPos(0, $h / 2); Start-Sleep -Milliseconds 100 }
    $null = [E2e.Win]::SetCursorPos(40, $h / 2); Start-Sleep 2
    Picture 'side-bar'
    $null = [E2e.Win]::SetCursorPos(600, 300)
    $cpu = { (Get-Process Deskslab | Measure-Object CPU -Sum).Sum }
    Start-Sleep 3; $a = & $cpu; Start-Sleep 10; $b = & $cpu
    Check 'idle, it uses under 2 % of one core' (($b - $a) -lt 0.2) "$([math]::Round(($b - $a) * 10, 2)) %"
}

Write-Host 'Update notice'
$answer = "$data\update.ini"
Check 'it is off until somebody chooses' (-not ((Get-Content $settings) -match '^updates='))
Check 'then nothing is asked' ((Run $installed '--check') -eq 0 -and -not (Test-Path $answer))
$kept = Get-Content $settings
$kept + 'updates=1' | Set-Content $settings
$online = try { [Net.Sockets.TcpClient]::new('github.com', 443).Dispose(); $true } catch { $false }
if ($online) {
    Check 'switched on, it asks GitHub' ((Run $installed '--check') -eq 0)
    Check 'and keeps a version number' ([bool] ((Get-Content $answer) -match '^latest=\d+\.\d+\.\d+$'))
    # half an hour ago, so that a question would show
    $past = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - 1800
    foreach ($case in @('', $false), @('start', $true), @('now', $true)) {
        "asked=$past", "answered=$past" | Set-Content $answer
        $code = Run $installed (@('--check') + @($case[0] | Where-Object { $_ }))
        $asked = -not ((Get-Content $answer) -contains "asked=$past")
        Check "half an hour later: --check $($case[0])" ($code -eq 0 -and $asked -eq $case[1])
    }
} else { Write-Host '  skipped: this PC is offline' }
$kept | Set-Content $settings

Write-Host 'Fake libraries next to the download'
$folder = Join-Path ([IO.Path]::GetTempPath()) "deskslab-fakes-$PID"
New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item $Exe "$folder\Deskslab.exe"
$fakes = [IO.Directory]::GetFiles("$env:SystemRoot\System32", '*.dll') | ForEach-Object { [IO.Path]::GetFileName($_) }
foreach ($f in $fakes) { [IO.File]::WriteAllText("$folder\$f", 'MZ, but not a library') }
foreach ($page in 'setup', 'home', 'bar') {
    Check "none of $($fakes.Count) is loaded: $page" ((Run "$folder\Deskslab.exe" '--shot', $page, "$folder\$page.png") -eq 0 -and (Test-Path "$folder\$page.png"))
}
if ((Split-Path $folder -Leaf) -like 'deskslab-fakes-*') { Remove-Item -LiteralPath $folder -Recurse -Force }

Write-Host 'Undoing and tidying again'
Check 'undo reports success' ((Run $installed '--undo', '--quiet') -eq 0)
Check 'the desktop is exactly as before' (-not (Compare-Object $before (Snapshot)))
Check 'a second undo has nothing to do' ((Run $installed '--undo', '--quiet') -eq 1)
Check 'tidy reports success' ((Run $installed '--tidy', '--quiet') -eq 0)
[IO.File]::WriteAllText("$desktop\notes.txt", 'a new one with the same name')
Check 'a second tidy reports success' ((Run $installed '--tidy', '--quiet') -eq 0)
Check 'a shortcut that was tidied away still works' (Test-Path "$desktop\Thesis\chapter..1.txt")
Check 'nothing is overwritten' ((Get-ChildItem "$workspace\02 Docs" -Filter 'notes*.txt').Count -eq 2)
Check 'undo of the second tidy' ((Run $installed '--undo', '--quiet') -eq 0)
Remove-Item "$desktop\notes.txt"

Write-Host 'Keeping it tidy'
function Tidied([string] $Path) { Until { $null = Run $installed '--auto'; Test-Path $Path } 5 }
$list = "$data\stays.txt"
Check 'it is off until somebody chooses' ((Get-Content $settings) -contains 'auto=0')
[IO.File]::WriteAllText("$desktop\there before.txt", 'x'); $null = [E2e.Win]::Age("$desktop\there before.txt", 60)
Check 'then nothing moves' ((Run $installed '--auto') -eq 0 -and (Test-Path "$desktop\there before.txt") -and -not (Test-Path $list))
(Get-Content $settings) -replace '^auto=.*', 'auto=1' | Set-Content $settings
Check 'switched on, it notes what stays' (Tidied $list)
[IO.File]::WriteAllText("$desktop\new one.txt", 'x')
New-Item -ItemType Directory -Force "$desktop\New folder", "$desktop\New trip" | Out-Null
'New folder', 'New trip' | ForEach-Object { [IO.File]::WriteAllText("$desktop\$_\plan.txt", 'x') }
$null = Run $installed '--auto'
Check 'what is new waits' ((Test-Path "$desktop\new one.txt") -and (Test-Path "$desktop\New trip"))
foreach ($f in 'new one.txt', 'New folder\plan.txt', 'New folder', 'New trip\plan.txt', 'New trip') { $null = [E2e.Win]::Age("$desktop\$f", 11) }
Check 'after ten minutes it moves' ((Tidied "$workspace\02 Docs\new one.txt") -and (Test-Path "$workspace\05 Folders\New trip\plan.txt"))
Check 'and what has moved gets a dot' ((Get-Content "$data\new.txt") -contains "$workspace\05 Folders\New trip")
Check 'a folder without a name does not' (Test-Path "$desktop\New folder\plan.txt")
Check 'what was there before does not' (Test-Path "$desktop\there before.txt")
Check 'undo brings it back' ((Run $installed '--undo', '--quiet') -eq 0 -and (Test-Path "$desktop\new one.txt"))
$null = [E2e.Win]::Age("$desktop\new one.txt", 60); $null = Run $installed '--auto'
Check 'and it stays then' (Test-Path "$desktop\new one.txt")
(Get-Content $settings) -replace '^auto=.*', 'auto=0' | Set-Content $settings
'there before.txt', 'new one.txt', 'New folder', 'New trip' | ForEach-Object { Remove-Item -LiteralPath "$desktop\$_" -Recurse }

Write-Host 'Updating over itself'
(Get-Content $settings) -replace '^scene=.*', 'scene=stillwater' | Set-Content $settings
# a person with an arrangement of their own, and what an old version would leave behind
[IO.File]::WriteAllText("$desktop\mine.txt", 'left here on purpose')
$arranged = Snapshot
Rename-Item "$workspace\04 Media" 'Films'
New-Item -ItemType Directory -Force "$data\stills", "$data\cache" | Out-Null
$old = "$data\stills\aurora-1920x1200-v0.9.0.png", "$data\cache\horizon-1920x1200-v0.bin", "$install\deskslab-old-1.tmp"
$other = "$data\stills\holiday-v0.9.0.png", "$data\stills\aurora.png", "$data\cache\notes.txt"
$old + $other | ForEach-Object { Set-Content $_ 'x' }
Check 'an update reports success' ((Run $Exe '--install', '--quiet') -eq 0)
Check 'it leaves the desktop alone' (-not (Compare-Object $arranged (Snapshot)))
Check 'it leaves the folders of the Workspace alone' ((Test-Path "$workspace\Films") -and -not (Test-Path "$workspace\04 Media"))
Check 'what the old version left is gone' (-not ($old | Where-Object { Test-Path $_ }))
Check 'and nothing else is' (-not ($other | Where-Object { -not (Test-Path $_) }))
Rename-Item "$workspace\Films" '04 Media'; Remove-Item "$desktop\mine.txt"
Check 'it keeps the settings' ((Setting 'scene=stillwater') -and (Setting 'icons=hidden'))
# from a version that did not know about icons: an update does not hide them
if (-not $Real) {
    (Get-Content $settings) -notmatch '^icons=' | Set-Content $settings
    Check 'an update from an older version reports success' ((Run $Exe '--install', '--quiet') -eq 0)
    Check 'it leaves the desktop icons alone' (Setting 'icons=untouched')
}
if ($Real) {
    Check 'the parts run again' ((Until { Part 'DeskslabSideBar' }) -and (Until { Part 'DeskslabWallpaperControl' }))
    Check 'the picture is the new scene' (Until { (Wallpaper) -like '*stillwater*' }) (Wallpaper)
    Start-Sleep 2; Picture 'still-water'
    $ui = Start-Process $installed -PassThru
    Check 'the window opens' (Until { Part 'DeskslabWindow' })
    Start-Sleep 3; Picture 'window'
    $null = [E2e.Win]::PostMessageW((Find 'DeskslabWindow'), 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
    Check 'and closes' ($ui.WaitForExit(10000))
    $null = Start-Process $installed '--guide' -PassThru # left open: removal has to close it
    Check 'the guide opens' (Until { Part 'DeskslabWindow' })
    Start-Sleep 2; Picture 'guide'
}
if (Test-Path $log) { Write-Host '--- log'; Get-Content $log -Encoding UTF8 | Write-Host; Write-Host '---' }

Write-Host 'Removing'
Check 'removal reports success' ((Run $installed '--uninstall', '--quiet', '--files-back') -eq 0)
Check 'the desktop is exactly as before' (-not (Compare-Object $before (Snapshot)))
Check 'the program is gone' (Until { -not (Test-Path $install) })
Check 'its data is gone' (-not (Test-Path $data))
Check 'the empty Workspace is gone' (-not (Test-Path $workspace))
Check 'the Start menu entry is gone' (-not (Test-Path "$menu\Deskslab.lnk"))
Check 'the Installed apps entry is gone' (-not (Test-Path "$registry\Uninstall\Deskslab"))
if ($Real) {
    Check 'nothing is running' (Until { -not (Get-Process Deskslab -ErrorAction SilentlyContinue) })
    Check 'the sign-in task is gone' (-not (Get-ScheduledTask Deskslab -ErrorAction SilentlyContinue))
    Check 'the desktop icons are back' ((Icons) -eq 'shown') (Icons)
    Check 'the old desktop picture is back' ((Wallpaper) -eq $oldPicture) "$(Wallpaper) instead of $oldPicture"
    Start-Sleep 1; Picture 'after-removal'

    Write-Host 'On a desktop with only a colour'
    $null = [E2e.Win]::SystemParametersInfoW(0x14, 0, [Text.StringBuilder]::new(''), 3)
    Check 'setup reports success' ((Run $Exe '--install', '--quiet', '--no-tidy', '--keep-icons') -eq 0)
    Check 'the desktop icons stay' ((Icons) -eq 'shown') (Icons)
    Check 'the desktop picture is Deskslab''s' (Until { (Wallpaper).StartsWith($data) }) (Wallpaper)
    Check 'removal reports success' ((Run $installed '--uninstall', '--quiet') -eq 0)
    Check 'the desktop has only a colour again' ((Wallpaper) -eq '') (Wallpaper)
} else {
    Check 'the test key is gone' (-not (Test-Path 'HKCU:\Software\Deskslab-Sandbox'))
    if ($root -and (Split-Path $root -Leaf) -like 'deskslab-e2e-*') { Remove-Item -LiteralPath $root -Recurse -Force }
}

if ($script:failed) { Write-Host "$($script:failed) checks failed"; exit 1 }
Write-Host 'All checks passed'
