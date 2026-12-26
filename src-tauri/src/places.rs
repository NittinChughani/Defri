// Only these constants can reach ShellExecute. Voice never supplies a scheme,
// a command line, or a path. Shell folders follow Windows folder redirection.
pub const PLACES: &[(&str, &str, &[&str])] = &[
    ("Recycle Bin", "shell:RecycleBinFolder", &["recycle bin folder", "recycling bin", "re cycle bin", "recycle been", "trash", "trash bin"]),
    ("This PC", "shell:MyComputerFolder", &["my computer", "this p c", "computer"]),
    ("Desktop", "shell:Desktop", &["desktop folder"]),
    ("Downloads", "shell:Downloads", &["download folder", "downloads folder"]),
    ("Documents", "shell:Personal", &["documents folder", "my documents"]),
    ("Pictures", "shell:My Pictures", &["pictures folder", "my pictures"]),
    ("Music", "shell:My Music", &["music folder", "my music"]),
    ("Videos", "shell:My Video", &["videos folder", "my videos"]),
    ("Screenshots", "shell:Screenshots", &["screenshots folder"]),
    ("Recent files", "shell:Recent", &["recent items"]),
    ("Control Panel", "shell:ControlPanelFolder", &["windows control panel"]),
    ("Bluetooth settings", "ms-settings:bluetooth", &["bluetooth", "blue tooth", "blue tooth settings"]),
    ("Wi-Fi settings", "ms-settings:network-wifi", &["wifi", "wifi settings", "wi fi", "wi fi settings", "wi-fi"]),
    ("Network settings", "ms-settings:network", &["network and internet", "internet settings"]),
    ("Display settings", "ms-settings:display", &["screen settings"]),
    ("Sound settings", "ms-settings:sound", &["audio settings"]),
    ("Microphone settings", "ms-settings:privacy-microphone", &["mic settings", "microphone privacy"]),
    ("Storage settings", "ms-settings:storagesense", &["storage"]),
    ("Windows Update", "ms-settings:windowsupdate", &["update settings"]),
    ("Installed apps", "ms-settings:appsfeatures", &["apps and features"]),
    ("Personalization", "ms-settings:personalization", &["personalisation"]),
    ("Power settings", "ms-settings:powersleep", &["battery settings"]),
    ("Mouse settings", "ms-settings:mousetouchpad", &[]),
    ("Taskbar settings", "ms-settings:taskbar", &[]),
    ("Camera", "microsoft.windows.camera:", &["windows camera"]),
    ("Clock", "ms-clock:", &["alarms", "windows clock"]),
    ("Photos", "ms-photos:", &["microsoft photos"]),
    ("Microsoft Store", "ms-windows-store:", &["windows store"]),
];

pub fn lookup(name: &str) -> Option<&'static str> {
    PLACES.iter().find(|(label, _, aliases)|
        label.eq_ignore_ascii_case(name) || aliases.contains(&name)
    ).map(|entry| entry.0)
}

pub fn address(label: &str) -> Option<&'static str> {
    PLACES.iter().find(|entry| entry.0 == label).map(|entry| entry.1)
}
