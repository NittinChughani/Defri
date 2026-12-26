# Run only against the freshly built executable in an isolated Windows job.
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--force-renderer-accessibility"
$process = Start-Process -FilePath "$PSScriptRoot/../src-tauri/target/release/defri.exe" -PassThru
function Find-DefriElement([string]$label) {
    $condition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::NameProperty, $label)
    $deadline = [DateTime]::UtcNow.AddSeconds(35)
    do {
        $process.Refresh()
        if ($process.HasExited) { throw "Defri exited early ($($process.ExitCode))" }
        if ($process.MainWindowHandle -ne [IntPtr]::Zero) {
            $root = [System.Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle)
            $item = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
            if ($item) { return $item }
        }
        Start-Sleep -Milliseconds 300
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Cannot find $label inside Defri"
}
function Invoke-DefriButton([string]$label) {
    $element = Find-DefriElement $label
    $invoke = $element.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $invoke.Invoke()
}
try {
    Invoke-DefriButton "Launch Calculator"
    Invoke-DefriButton "Submit task"
    $null = Find-DefriElement "Approve once"
    Invoke-DefriButton "Edit"
    $null = Find-DefriElement "Task"
    Invoke-DefriButton "Floating mode"
    $null = Find-DefriElement "Expand"
    Write-Output "Verified the release WebView, Rust command review and floating window."
} finally {
    if (-not $process.HasExited) {
        $null = $process.CloseMainWindow()
        if (-not $process.WaitForExit(3000)) { $process.Kill() }
    }
}
