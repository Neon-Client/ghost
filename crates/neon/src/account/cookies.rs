use std::{
    fs, io,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

use parking_lot::Mutex;
use rfd::FileDialog;
use serde_json::Value;

const COOKIE_DOMAINS: [&str; 2] = ["login.live.com", "live.com"];

const MAX_DROP_BYTES: u64 = 1 << 20;

static DROPPED: Mutex<Option<DroppedCookies>> = Mutex::new(None);

pub enum DroppedCookies {
    Ready(String),
    NoCookies,
    Unreadable(io::ErrorKind),
}

pub fn pick_file() {
    static PICKING: AtomicBool = AtomicBool::new(false);

    if PICKING.swap(true, Ordering::SeqCst) {
        return;
    }

    thread::spawn(|| {
        let picked = FileDialog::new()
            .set_title("Open cookie file")
            .add_filter("Cookie files", &["txt", "json"])
            .add_filter("All files", &["*"])
            .pick_file();

        if let Some(path) = picked {
            deliver_drop(path);
        }

        PICKING.store(false, Ordering::SeqCst);
    });
}

pub fn deliver_drop(path: impl AsRef<Path>) -> bool {
    let dropped = read_dropped(path.as_ref());
    let ready = matches!(dropped, DroppedCookies::Ready(_));

    *DROPPED.lock() = Some(dropped);

    ready
}

pub fn take_drop() -> Option<DroppedCookies> {
    DROPPED.lock().take()
}

fn read_dropped(path: &Path) -> DroppedCookies {
    match fs::metadata(path) {
        Ok(metadata) if metadata.len() > MAX_DROP_BYTES => return DroppedCookies::NoCookies,
        Ok(_) => {}
        Err(error) => return DroppedCookies::Unreadable(error.kind()),
    }

    match fs::read_to_string(path) {
        Ok(contents) => match cookie_header(&contents) {
            Some(cookies) => DroppedCookies::Ready(cookies),
            None => DroppedCookies::NoCookies,
        },
        Err(error) => DroppedCookies::Unreadable(error.kind()),
    }
}

pub fn cookie_header(pasted: &str) -> Option<String> {
    let pasted = pasted.trim_start_matches('\u{feff}').trim();

    let pairs = if let Ok(Value::Array(entries)) = serde_json::from_str(pasted) {
        from_json(&entries)
    } else if pasted.contains('\t') {
        from_cookie_file(pasted)
    } else {
        from_header(pasted)
    };

    (!pairs.is_empty()).then(|| pairs.join("; "))
}

fn from_json(entries: &[Value]) -> Vec<String> {
    let collected = entries.iter().filter_map(|entry| {
        let domain = entry["domain"].as_str();

        if let Some(domain) = domain
            && !is_sign_in_domain(domain)
        {
            return None;
        }

        let name = entry["name"].as_str()?.trim();
        let value = entry["value"].as_str()?.trim();

        (!name.is_empty() && !value.is_empty()).then(|| {
            (
                domain.is_none_or(is_login_domain),
                name.to_owned(),
                value.to_owned(),
            )
        })
    });

    deduplicate(collected)
}

fn from_cookie_file(contents: &str) -> Vec<String> {
    let collected = contents
        .lines()
        .map(|line| line.strip_prefix("#HttpOnly_").unwrap_or(line))
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let columns: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
            let [domain, _, _, _, _, name, value] = columns.try_into().ok()?;
            let name = name.trim();
            let value = value.trim();

            (is_sign_in_domain(domain) && !name.is_empty() && !value.is_empty())
                .then(|| (is_login_domain(domain), name.to_owned(), value.to_owned()))
        });

    deduplicate(collected)
}

fn deduplicate(entries: impl IntoIterator<Item = (bool, String, String)>) -> Vec<String> {
    let mut kept: Vec<(bool, String, String)> = Vec::new();

    for (specific, name, value) in entries {
        if let Some(existing) = kept.iter_mut().find(|(_, existing, _)| *existing == name) {
            if specific || !existing.0 {
                existing.0 = specific;
                existing.2 = value;
            }
        } else {
            kept.push((specific, name, value));
        }
    }

    kept.into_iter()
        .map(|(_, name, value)| format!("{name}={value}"))
        .collect()
}

fn from_header(header: &str) -> Vec<String> {
    header
        .strip_prefix("Cookie:")
        .or_else(|| header.strip_prefix("cookie:"))
        .unwrap_or(header)
        .split([';', '\n'])
        .map(str::trim)
        .filter(|pair| {
            pair.split_once('=')
                .is_some_and(|(name, _)| !name.is_empty())
        })
        .map(str::to_owned)
        .collect()
}

fn is_sign_in_domain(domain: &str) -> bool {
    let domain = domain.trim_start_matches('.');

    COOKIE_DOMAINS
        .iter()
        .any(|allowed| domain.eq_ignore_ascii_case(allowed))
}

fn is_login_domain(domain: &str) -> bool {
    domain
        .trim_start_matches('.')
        .eq_ignore_ascii_case("login.live.com")
}
