# Run only against the freshly built executable in an isolated Windows job.
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Windows.Forms
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--force-renderer-accessibility"
# Keep all Windows packaging profiles on the shared WebView2 Runtime.
$tauri = Join-Path $PSScriptRoot "../src-tauri"
$base = Get-Content "$tauri/tauri.conf.json" -Raw | ConvertFrom-Json
$mode = $base.bundle.windows.webviewInstallMode
if ($mode.type -cne "downloadBootstrapper" -or $mode.silent -ne $true) {
    throw "Setup must download the WebView2 bootstrapper silently when needed."
}
foreach ($profileName in @("production", "compact", "offline")) {
    $config = Get-Content "$tauri/$profileName.json" -Raw | ConvertFrom-Json
    if ($config.bundle.windows.PSObject.Properties["webviewInstallMode"]) {
        throw "$profileName must inherit the shared WebView2 install mode."
    }
}
$setup = Get-ChildItem "$PSScriptRoot/../src-tauri/target/release/bundle/nsis/*.exe" | Select-Object -First 1
$install = Join-Path $env:RUNNER_TEMP "DefriInstalled"
$installer = Start-Process -FilePath $setup.FullName -ArgumentList "/S", "/D=$install" -Wait -PassThru
if ($installer.ExitCode -ne 0) { throw "Installation failed" }
if (Get-ChildItem $install -File -Recurse -Filter "msedgewebview2.exe") {
    throw "Setup installed an app-local WebView2 Runtime."
}
Write-Output "Verified shared WebView2 packaging."
Write-Output "Installer size $($setup.Length) bytes"
$installedSize = (Get-ChildItem $install -File -Recurse | Measure-Object -Property Length -Sum).Sum
Write-Output "Installed files $installedSize bytes"
Get-Content (Join-Path $env:RUNNER_TEMP "voice.timings.txt")
Get-Content (Join-Path $env:RUNNER_TEMP "voice.editor.txt")
Get-Content (Join-Path $env:RUNNER_TEMP "voice.browser.timings.txt")
if ($setup.Length -gt 1900MB) { throw "Offline installer exceeded its size budget" }
foreach ($file in @("speech/model/model.bin","vision/model.gguf","vision/projector.gguf","english/libvosk.dll","english/model/am/final.mdl","english/model/graph/Gr.fst","speech/python.exe","speech/recognize.py","vision/llama-server.exe")) {
    $copy = Get-FileHash "$install/runtime/$file"
    $source = Get-FileHash "$PSScriptRoot/../src-tauri/runtime/$file"
    if ($copy.Hash -ne $source.Hash) { throw "Installer changed $file" }
}
$env:DEFRI_TEST_WAV = Join-Path $env:RUNNER_TEMP "voice.wav"
# The installed executable must start its real speech worker and recognize
# audio using installed resources. Also exercise a Unicode resource path.
function Test-InstalledSpeech([string]$runtime) {
    $check = Start-Process -FilePath "$install/defri.exe" -ArgumentList @("--speech-check", "`"$runtime`"", "`"$env:DEFRI_TEST_WAV`"") -Wait -PassThru
    if ($check.ExitCode -ne 0) { throw "Installed speech check failed for $runtime" }
}
$recognizer = Start-Process -FilePath "$install/runtime/speech/python.exe" -WorkingDirectory "$install/runtime/speech" -ArgumentList "-IB","recognize.py","--check" -Wait -PassThru
if ($recognizer.ExitCode -ne 0) { throw "Installed offline speech runtime failed" }
Write-Output "Verified installed speech model and interpreter."
# Resolve the same virtual folder as Defri without opening or changing files.
$shell = New-Object -ComObject Shell.Application
$bin = $shell.Namespace("shell:RecycleBinFolder")
if (!$bin -or $bin.Self.Path -ne $shell.Namespace(10).Self.Path) { throw "Recycle Bin shell resolution failed" }
Write-Output "Verified Windows Recycle Bin shell destination."
Test-InstalledSpeech "$install/runtime"
$unicodeRoot = Join-Path $env:RUNNER_TEMP ("Speech-" + [char]0x00E9)
New-Item -ItemType Directory -Force -Path $unicodeRoot | Out-Null
Copy-Item "$install/runtime/english" "$unicodeRoot/english" -Recurse
Test-InstalledSpeech $unicodeRoot
Write-Output "Installed speech routed Calculator and minimized disposable windows from standard and Unicode paths."
$process = Start-Process -FilePath "$install/defri.exe" -PassThru
function Find-DefriElement([string]$label, [switch]$Button) {
    Write-Output "Waiting for $label" | Out-Host
    $condition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::NameProperty, $label)
    if ($Button) {
        $buttonType = [System.Windows.Automation.PropertyCondition]::new(
            [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
            [System.Windows.Automation.ControlType]::Button)
        $condition = [System.Windows.Automation.AndCondition]::new($condition, $buttonType)
    }
    $deadline = [DateTime]::UtcNow.AddSeconds(35)
    do {
        $process.Refresh()
        if ($process.HasExited) { throw "Defri exited early ($($process.ExitCode))" }
        if ($process.MainWindowHandle -ne [IntPtr]::Zero) {
            $root = [System.Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle)
            $item = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
            # WebView2 can briefly expose the previous disabled state while
            # the renderer applies the result of the preceding click.
            if ($item -and $item.Current.IsEnabled -and -not $item.Current.IsOffscreen) {
                Write-Output "$label is visible and enabled" | Out-Host
                return $item
            }
        }
        Start-Sleep -Milliseconds 300
    } while ([DateTime]::UtcNow -lt $deadline)
    if ($root) {
        $visible = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants,
            [System.Windows.Automation.Condition]::TrueCondition)
        foreach ($child in $visible) {
            Write-Output "$($child.Current.Name) $($child.Current.ControlType.ProgrammaticName) enabled=$($child.Current.IsEnabled)" | Out-Host
        }
    }
    throw "Cannot find an enabled $label inside Defri"
}
function Invoke-DefriButton([string]$label) {
    $element = Find-DefriElement $label -Button
    $element.SetFocus()
    Start-Sleep -Milliseconds 350
    $invoke = $element.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $invoke.Invoke()
    Write-Output "Invoked $label"
    Start-Sleep -Milliseconds 1100
    # Only exercise navigation controls. If the WebView consumed the first
    # activation to acquire focus, retry via its focused keyboard control.
    $focused = [System.Windows.Automation.AutomationElement]::FocusedElement
    if ($focused -and $focused.Current.Name -eq $label -and
        [System.Windows.Automation.Automation]::Compare($element,$focused)) {
        Write-Output "Activating the still-focused $label with Enter"
        [System.Windows.Forms.SendKeys]::SendWait("{ENTER}")
        Start-Sleep -Milliseconds 800
    }
}
try {
    $null = Find-DefriElement "Settings" -Button
    Start-Sleep -Seconds 2
    Invoke-DefriButton "Settings"
    Invoke-DefriButton "Done"
    Invoke-DefriButton "Continue with keyboard only"
    $bar = Find-DefriElement "Keyboard" -Button
    if ($bar.Current.BoundingRectangle.Top -gt 140) { throw "Assistant did not dock at the top" }
    Invoke-DefriButton "Assistant menu"
    Invoke-DefriButton "Write a note"
    Invoke-DefriButton "Submit task"
    $null = Find-DefriElement "Choose folder" -Button
    Invoke-DefriButton "Edit"
    $null = Find-DefriElement "Task"
    Write-Output "Verified the installed app, permissions, top bar and action review."
} finally {
    if (-not $process.HasExited) {
        $null = $process.CloseMainWindow()
        if (-not $process.WaitForExit(3000)) { $process.Kill() }
    }
}
