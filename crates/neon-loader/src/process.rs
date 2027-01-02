use std::fmt;

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameVersion {
    V1_7_10,
    V1_8_9,
    V26_2,
    V26_3,
    V26_4,
    V26_4_1,
}

#[derive(Clone, Debug)]
pub struct MinecraftInfo {
    pub pid: i32,
    pub label: String,
    pub version: Option<GameVersion>,
    pub start_time: u64,
}

impl fmt::Display for GameVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::V1_7_10 => "1.7.10",
            Self::V1_8_9 => "1.8.9",
            Self::V26_2 => "26.2",
            Self::V26_3 => "26.3",
            Self::V26_4 => "26.4",
            Self::V26_4_1 => "26.4.1",
        })
    }
}

pub fn list_minecraft() -> Result<Vec<MinecraftInfo>, sysinfo::Error> {
    let mut system = System::new()?;

    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::OnlyIfNotSet),
    );

    #[cfg(target_os = "windows")]
    let titles_by_pid = window_titles();

    let mut found: Vec<MinecraftInfo> = system
        .processes()
        .iter()
        .filter(|(_, process)| process.thread_kind().is_none())
        .filter_map(|(pid, process)| {
            #[cfg(target_os = "linux")]
            let maps = std::fs::read_to_string(format!("/proc/{pid}/maps")).ok()?;

            #[cfg(target_os = "windows")]
            let maps = crate::inject::modules(pid.as_u32())
                .ok()?
                .into_iter()
                .map(|module| module.name)
                .collect::<Vec<_>>()
                .join("\n");

            let args: Vec<String> = process
                .cmd()
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect();

            #[cfg(target_os = "windows")]
            let titles = titles_by_pid
                .get(&pid.as_u32())
                .map(Vec::as_slice)
                .unwrap_or_default();
            #[cfg(target_os = "linux")]
            let titles: &[String] = &[];

            if !is_minecraft(&args, &maps, titles) {
                return None;
            }

            Some(MinecraftInfo {
                pid: pid.as_u32() as i32,
                label: detect_label(&args, titles),
                version: detect_version(&args, titles),
                start_time: process.start_time(),
            })
        })
        .collect();

    found.sort_by(|a, b| {
        b.start_time
            .cmp(&a.start_time)
            .then_with(|| b.pid.cmp(&a.pid))
    });

    Ok(found)
}

pub fn find_minecraft() -> Result<Option<Pid>, sysinfo::Error> {
    Ok(list_minecraft()?
        .first()
        .map(|info| Pid::from_u32(info.pid as u32)))
}

pub fn minecraft_info(pid: i32) -> Result<Option<MinecraftInfo>, sysinfo::Error> {
    Ok(list_minecraft()?.into_iter().find(|info| info.pid == pid))
}

fn argument_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].as_str())
}

fn extract_version(token: &str) -> Option<&str> {
    token
        .split(|ch: char| !ch.is_ascii_digit() && ch != '.')
        .map(|part| part.trim_matches('.'))
        .find(|part| {
            let mut numbers = part.split('.');

            let major = numbers.next().unwrap_or_default();
            let minor = numbers.next();

            (major == "1" && minor.is_some() || major == "26")
                && minor.is_none_or(|minor| !minor.is_empty())
                && numbers.all(|number| !number.is_empty())
        })
}

fn window_version(titles: &[String]) -> Option<&str> {
    titles.iter().find_map(|title| {
        let lowercase = title.to_ascii_lowercase();
        ["minecraft", "lunar client", "badlion", "labymod"]
            .iter()
            .find_map(|marker| {
                let start = lowercase.find(marker)? + marker.len();
                extract_version(&title[start..])
            })
    })
}

fn jar_version(entry: &str) -> Option<&str> {
    let (parent, file) = entry.rsplit_once(['/', '\\']).unwrap_or(("", entry));
    let stem = file.strip_suffix(".jar")?;

    if let Some(version) = stem.strip_prefix("minecraft-") {
        return extract_version(version);
    }

    let directory = parent.rsplit(['/', '\\']).next()?;

    if directory == stem && extract_version(stem) == Some(stem) {
        return Some(stem);
    }

    None
}

fn version_name<'a>(args: &'a [String], titles: &'a [String]) -> Option<&'a str> {
    window_version(titles)
        .or_else(|| argument_value(args, "--version").and_then(extract_version))
        .or_else(|| argument_value(args, "--assetIndex").and_then(extract_version))
        .or_else(|| {
            args.iter()
                .flat_map(|arg| arg.split([':', ';']))
                .find_map(jar_version)
        })
}

fn detect_version(args: &[String], titles: &[String]) -> Option<GameVersion> {
    match version_name(args, titles)? {
        "1.7.10" => Some(GameVersion::V1_7_10),
        "1.8" | "1.8.9" => Some(GameVersion::V1_8_9),
        "26.2" => Some(GameVersion::V26_2),
        "26" | "26.3" => Some(GameVersion::V26_3),
        "26.4" => Some(GameVersion::V26_4),
        "26.4.1" => Some(GameVersion::V26_4_1),
        _ => None,
    }
}

fn detect_label(args: &[String], titles: &[String]) -> String {
    let joined = args
        .iter()
        .chain(titles)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let client = if joined.contains("badlion") {
        "Badlion Client"
    } else if joined.contains("lunar") {
        "Lunar Client"
    } else if joined.contains("labymod") {
        "LabyMod"
    } else if joined.contains("sapphire") {
        "Sapphire Client"
    } else if joined.contains("fabric") || joined.contains("knotclient") {
        "Fabric"
    } else if joined.contains("neoforge") {
        "NeoForge"
    } else if joined.contains("forge") {
        "Forge"
    } else {
        "Minecraft"
    };

    let version = detect_version(args, titles)
        .map(|version| version.to_string())
        .or_else(|| version_name(args, titles).map(str::to_owned));

    match version {
        Some(ver) => format!("{client} ({ver})"),
        _ => client.to_owned(),
    }
}

fn is_minecraft(args: &[String], maps: &str, titles: &[String]) -> bool {
    const MARKERS: [&str; 9] = [
        "net.minecraft.client.main.Main",
        "net.minecraft.launchwrapper.Launch",
        "net.fabricmc.loader.impl.launch.knot.KnotClient",
        "net.neoforged.fml.startup.Client",
        "cpw.mods.bootstraplauncher.BootstrapLauncher",
        "net.fabricmc.devlaunchinjector.Main",
        "GradleStart",
        "org.prismlauncher.EntryPoint",
        "org.multimc.EntryPoint",
    ];

    let mapped = |prefix: &str| {
        maps.lines()
            .filter_map(|line| line.rsplit(['/', '\\']).next())
            .any(|file| file.to_ascii_lowercase().starts_with(prefix))
    };
    let launched_as_client = args
        .iter()
        .any(|argument| MARKERS.iter().any(|marker| argument == marker));

    #[cfg(target_os = "linux")]
    let (jvm, lwjgl) = ("libjvm.so", "liblwjgl");

    #[cfg(target_os = "windows")]
    let (jvm, lwjgl) = ("jvm.dll", "lwjgl");

    let has_game_arguments = argument_value(args, "--gameDir").is_some()
        && argument_value(args, "--version").is_some()
        && (argument_value(args, "--assetsDir").is_some()
            || argument_value(args, "--assetIndex").is_some());

    let has_game_jar = args
        .iter()
        .flat_map(|arg| arg.split([':', ';']))
        .any(|entry| jar_version(entry).is_some());

    let has_game_window = titles.iter().any(|title| {
        let title = title.to_ascii_lowercase();
        ["minecraft", "lunar client", "badlion", "labymod"]
            .iter()
            .any(|marker| title.contains(marker))
    });

    mapped(jvm)
        && (launched_as_client
            || mapped(lwjgl) && (has_game_arguments || has_game_window || has_game_jar))
}

#[cfg(target_os = "windows")]
fn window_titles() -> std::collections::HashMap<u32, Vec<String>> {
    use std::collections::HashMap;

    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM},
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
            IsWindowVisible,
        },
    };

    unsafe extern "system" fn collect(window: HWND, data: LPARAM) -> i32 {
        unsafe {
            if IsWindowVisible(window) == 0 {
                return 1;
            }

            let length = GetWindowTextLengthW(window);

            if length <= 0 {
                return 1;
            }

            let mut pid = 0;

            GetWindowThreadProcessId(window, &mut pid);

            let mut title = vec![0; (length as usize + 1).min(32768)];

            let copied = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32);

            if pid != 0 && copied > 0 {
                let titles = &mut *(data as *mut HashMap<u32, Vec<String>>);

                titles
                    .entry(pid)
                    .or_default()
                    .push(String::from_utf16_lossy(&title[..copied as usize]));
            }
        }
        1
    }

    let mut titles = HashMap::new();

    unsafe {
        EnumWindows(Some(collect), &mut titles as *mut _ as LPARAM);
    }
    titles
}
