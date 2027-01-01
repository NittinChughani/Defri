$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Speech
$voice = New-Object System.Speech.Synthesis.SpeechSynthesizer
try {
    $format = [System.Speech.AudioFormat.SpeechAudioFormatInfo]::new(16000, [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen, [System.Speech.AudioFormat.AudioChannel]::Mono)
    $voice.SetOutputToWaveFile($env:DEFRI_TEST_WAV, $format)
    $voice.Speak("Please open the calculator.")
    $voice.SetOutputToNull()
    $voice.SetOutputToWaveFile([IO.Path]::ChangeExtension($env:DEFRI_TEST_WAV, "window.wav"), $format)
    $voice.Speak("Minimize the window.")
    $voice.SetOutputToNull()
    $voice.SetOutputToWaveFile([IO.Path]::ChangeExtension($env:DEFRI_TEST_WAV, "browser.wav"), $format)
    $voice.Speak("Open Instagram in Brave.")
    $voice.SetOutputToNull()
    $voice.SetOutputToWaveFile([IO.Path]::ChangeExtension($env:DEFRI_TEST_WAV, "recycle.wav"), $format)
    $voice.Speak("Open Recycle Bin.")
    $voice.SetOutputToNull()
    $voice.SetOutputToWaveFile([IO.Path]::ChangeExtension($env:DEFRI_TEST_WAV, "search.wav"), $format)
    $voice.Speak("Search YouTube in the search bar.")
    $voice.SetOutputToNull()
    $voice.SetOutputToWaveFile([IO.Path]::ChangeExtension($env:DEFRI_TEST_WAV, "youtube.wav"), $format)
    $voice.Speak("Open YouTube.")
    $voice.SetOutputToNull()
    $voice.SetOutputToWaveFile([IO.Path]::ChangeExtension($env:DEFRI_TEST_WAV, "negative.wav"), $format)
    $voice.Speak("Do not close the window.")
    $voice.SetOutputToNull()
    $voice.SetOutputToWaveFile([IO.Path]::ChangeExtension($env:DEFRI_TEST_WAV, "maximize.wav"), $format)
    $voice.Speak("Maximize the window.")
} finally { $voice.Dispose() }
