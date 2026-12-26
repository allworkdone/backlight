# Installs the app, uses it and removes it again. For GitHub's machine: it replaces the settings of whoever runs it.
$ErrorActionPreference = "Stop"
if (-not $env:CI) { throw "Only for a machine that is thrown away afterwards." }
Set-Location $PSScriptRoot
New-Item -ItemType Directory -Force screens | Out-Null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

$setup = (Get-Item target/installer/*.exe).FullName
$app = "$env:LOCALAPPDATA\Programs\Backlight\Backlight.exe"
$run = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
function Check($what, $ok) { if (-not $ok) { throw "FAILED: $what" }; "ok: $what" }
function Install { Start-Process $setup "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART" -Wait }
function Running { @(Get-Process Backlight -ErrorAction SilentlyContinue) }
function Screen($name) {
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $p = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    [System.Drawing.Graphics]::FromImage($p).CopyFromScreen(0, 0, 0, 0, $p.Size)
    $p.Save("$PWD\screens\$name.png")
}

Install
Check "installed" (Test-Path $app)
Start-Process $app
Start-Sleep 5
Check "runs" ((Running).Count -eq 1)
Check "shows its window" ((Running)[0].MainWindowTitle -eq "Backlight")
Screen "first-start"
Start-Process $app -Wait
Check "a second copy ends" ((Running).Count -eq 1)
Install
Check "installing again ends the running copy" ((Running).Count -eq 0)

# As if setup had been finished.
$part = (Get-PnpDevice -Class Monitor -Status OK)[0].InstanceId.Split("\")
$monitor = "$($part[0])#$($part[1])#$($part[2].ToLower())".Replace("uid", "UID")
$folder = "$env:APPDATA\Backlight"
New-Item -ItemType Directory -Force $folder | Out-Null
@{ setup_done = $true; display = "\\?\$monitor#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}" } | ConvertTo-Json | Set-Content "$folder\settings.json"
Start-Process $app "--hidden"
Start-Sleep 5
$p = (Running)[0]
Check "starts hidden" ($p.MainWindowTitle -eq "")
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$all = [System.Windows.Automation.AutomationElement]::RootElement
function Named($text, $fits = { $true }) {
    $all.FindAll("Descendants", [System.Windows.Automation.Condition]::TrueCondition) |
        Where-Object { $_.Current.Name -like $text -and (& $fits $_) } | Select-Object -First 1
}
# A label and its control share a name, so ask for the one that can do it.
function Able($text, $pattern) {
    $e = Named $text { param($e) $e.GetSupportedPatterns() -contains $pattern::Pattern }
    if (-not $e) { throw "FAILED: nothing called '$text' offers $pattern" }
    $e.GetCurrentPattern($pattern::Pattern)
}
$invoke, $range, $toggle = [System.Windows.Automation.InvokePattern], [System.Windows.Automation.RangeValuePattern], [System.Windows.Automation.TogglePattern]
(Able "Show Hidden Icons" $invoke).Invoke()
Start-Sleep 2
Screen "tray"
Check "has an icon beside the clock" (Named "Backlight: *")
$before = $p.TotalProcessorTime.TotalSeconds
Start-Sleep 15
$p.Refresh()
"Hidden, still screen: {0:N2} % of one core, {1:N1} MB private" -f (($p.TotalProcessorTime.TotalSeconds - $before) / 15 * 100), ($p.PrivateMemorySize64 / 1MB)
Start-Process $app -Wait
Start-Sleep 3
Screen "opened-again"
$p.Refresh()
Check "a second start opens the window" ($p.MainWindowTitle -eq "Backlight")

# Use it like a person would.
function Tree($name) {
    $window = Named "Backlight" { param($e) $e.Current.ProcessId -eq $p.Id }
    $window.FindAll("Descendants", [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object {
        "$($_.Current.ControlType.ProgrammaticName) '$($_.Current.Name)' focusable=$($_.Current.IsKeyboardFocusable) $($_.GetSupportedPatterns().ProgrammaticName)"
    } | Set-Content "screens/$name.txt"
}
function Page($name) { (Able $name $invoke).Invoke(); Start-Sleep 1; Tree $name; Screen $name }
function Keys($name, $keys) {
    $e = Named $name { param($e) $e.Current.IsKeyboardFocusable }
    if (-not $e) { throw "FAILED: nothing called '$name' takes the keyboard" }
    $e.SetFocus()
    Start-Sleep -Milliseconds 300
    [System.Windows.Forms.SendKeys]::SendWait($keys)
    Start-Sleep 1
}
function Saved { Start-Sleep 2; Get-Content "$folder\settings.json" -Raw | ConvertFrom-Json }
Page "Colour"
(Able "Saturation" $range).SetValue(2)
Check "a slider changes its setting" ((Saved).config.color.saturation_gain -eq 2)
Page "Device"
Keys "Lights on the strip" "^a160{ENTER}"
Check "a typed number is used" ((Saved).config.device.total -eq 160)
Keys "Lights on the strip" "^a3{ENTER}"
Check "a number that does not fit is refused" ((Saved).config.device.total -eq 160)
Screen "refused"
Page "Layout"
Keys "Top" "^a40{ENTER}"
Check "the layout follows" ((Saved).config.layout.top -eq 40)
Add-Type -Namespace Native -Name Mouse -MemberDefinition '[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, uint data, IntPtr extra);'
function Mouse($x, $y, $flags) {
    [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point ([int]$x), ([int]$y)
    Start-Sleep -Milliseconds 100
    if ($flags) { [Native.Mouse]::mouse_event($flags, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 100 }
}
$light = (Named "Light 50" { param($e) $e.GetSupportedPatterns() -contains $invoke::Pattern }).Current.BoundingRectangle
$x, $y = ($light.X + $light.Width / 2), ($light.Y + $light.Height / 2)
Mouse $x $y 2
foreach ($step in 1..6) { Mouse $x ($y + 10 * $step) }
Mouse $x ($y + 60) 4
$moved = @((Saved).config.layout.overrides.PSObject.Properties.Name)
Check "the mouse drags one light" ($moved.Count -eq 1)
[System.Windows.Forms.SendKeys]::SendWait("{RIGHT}%{DOWN}")
Check "arrow keys pick and move the next" (@((Saved).config.layout.overrides.PSObject.Properties.Name).Count -eq 2)
Screen "used"
(Able "Undo" $invoke).Invoke()
(Able "Undo" $invoke).Invoke()
Check "undo takes both back" (-not (Saved).config.layout.overrides.PSObject.Properties.Name)
Page "General"
(Able "Start when I sign in" $toggle).Toggle()
Start-Sleep 1
Check "starts at sign-in when asked" ((Get-ItemProperty $run).Backlight -eq "`"$app`" --hidden")

Start-Process $app "--quit" -Wait
Check "quits when asked" ((Running).Count -eq 0)
Start-Process $app "--hidden"
Start-Sleep 3
Start-Process "$env:LOCALAPPDATA\Programs\Backlight\unins000.exe" "/VERYSILENT /SUPPRESSMSGBOXES" -Wait
Start-Sleep 3
Check "removed" (-not (Test-Path $app) -and (Running).Count -eq 0)
Check "no longer starts at sign-in" (-not (Get-ItemProperty $run).Backlight)
