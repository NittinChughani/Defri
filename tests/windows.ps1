# Run only against the freshly built executable in an isolated Windows job.
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--force-renderer-accessibility"
$process = Start-Process -FilePath "$PSScriptRoot/../src-tauri/target/release/defri.exe" -PassThru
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
    $invoke = $element.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $invoke.Invoke()
    Write-Output "Invoked $label"
    Start-Sleep -Milliseconds 550
}
try {
    Invoke-DefriButton "Launch Calculator"
    Invoke-DefriButton "Submit task"
    $null = Find-DefriElement "Approve once" -Button
    Invoke-DefriButton "Edit"
    $null = Find-DefriElement "Task"
    Invoke-DefriButton "Floating mode"
    $null = Find-DefriElement "Expand" -Button
    Write-Output "Verified the release WebView, Rust command review and floating window."
} finally {
    if (-not $process.HasExited) {
        $null = $process.CloseMainWindow()
        if (-not $process.WaitForExit(3000)) { $process.Kill() }
    }
}
