use std::{collections::HashMap, io::Cursor, thread};

use base64::Engine as _;
use neon_ui::Image;
use parking_lot::Mutex;
use serde_json::Value;
use ureq::Agent;

use crate::account::auth;

const PROFILE_BY_NAME_URL: &str = "https://api.mojang.com/users/profiles/minecraft";
const SESSION_PROFILE_URL: &str = "https://sessionserver.mojang.com/session/minecraft/profile";
const MAX_SKIN_BYTES: u64 = 1 << 20;

enum Entry {
    Loading,
    Ready(Image),
    Missing,
}

static HEADS: Mutex<Option<HashMap<String, Entry>>> = Mutex::new(None);

pub fn get(uuid: &str, name: &str, online: bool) -> Option<Image> {
    let key = normalize_uuid(uuid);

    if key.is_empty() {
        return None;
    }

    let mut guard = HEADS.lock();

    let cache = guard.get_or_insert_with(HashMap::new);

    match cache.get(&key) {
        Some(Entry::Ready(image)) => return Some(image.clone()),
        Some(Entry::Loading | Entry::Missing) => return None,

        None => {
            cache.insert(key.clone(), Entry::Loading);
        }
    }

    drop(guard);

    let name = name.to_owned();

    thread::spawn(move || {
        let fetched = fetch_head(&key, &name, online);

        store(key, fetched);
    });

    None
}

pub fn prefetch_url(uuid: &str, skin_url: String) {
    let key = normalize_uuid(uuid);

    if key.is_empty() || skin_url.is_empty() {
        return;
    }

    {
        let mut guard = HEADS.lock();

        let cache = guard.get_or_insert_with(HashMap::new);

        cache.insert(key.clone(), Entry::Loading);
    }

    thread::spawn(move || {
        let agent = auth::http_agent();
        let fetched = download_head(&agent, &skin_url);

        store(key, fetched);
    });
}

pub fn evict(uuid: &str) {
    let key = normalize_uuid(uuid);

    if let Some(cache) = HEADS.lock().as_mut() {
        cache.remove(&key);
    }
}

fn store(key: String, image: Option<Image>) {
    let mut guard = HEADS.lock();

    let cache = guard.get_or_insert_with(HashMap::new);

    cache.insert(key, image.map_or(Entry::Missing, Entry::Ready));
}

fn normalize_uuid(uuid: &str) -> String {
    uuid.chars()
        .filter(|character| *character != '-')
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

fn fetch_head(uuid: &str, name: &str, online: bool) -> Option<Image> {
    let agent = auth::http_agent();
    let profile_uuid = if online {
        uuid.to_owned()
    } else {
        lookup_uuid(&agent, name)?
    };

    let skin_url = lookup_skin_url(&agent, &profile_uuid)?;

    download_head(&agent, &skin_url)
}

fn lookup_uuid(agent: &Agent, name: &str) -> Option<String> {
    let url = format!("{PROFILE_BY_NAME_URL}/{name}");
    let mut response = agent.get(&url).call().ok()?;

    if response.status().as_u16() != 200 {
        return None;
    }

    let text = response.body_mut().read_to_string().ok()?;
    let body: Value = serde_json::from_str(&text).ok()?;

    body["id"].as_str().map(normalize_uuid)
}

fn lookup_skin_url(agent: &Agent, uuid: &str) -> Option<String> {
    let url = format!("{SESSION_PROFILE_URL}/{uuid}");
    let mut response = agent.get(&url).call().ok()?;

    if response.status().as_u16() != 200 {
        return None;
    }

    let text = response.body_mut().read_to_string().ok()?;
    let profile: Value = serde_json::from_str(&text).ok()?;
    let encoded = profile["properties"]
        .as_array()?
        .iter()
        .find(|property| property["name"].as_str() == Some("textures"))?["value"]
        .as_str()?;

    let decoded = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .ok()?;
    let textures: Value = serde_json::from_slice(&decoded).ok()?;

    textures["textures"]["SKIN"]["url"]
        .as_str()
        .map(str::to_owned)
}

fn download_head(agent: &Agent, skin_url: &str) -> Option<Image> {
    let url = skin_url
        .strip_prefix("http://textures.minecraft.net/")
        .map_or_else(
            || skin_url.to_owned(),
            |rest| format!("https://textures.minecraft.net/{rest}"),
        );
    let mut response = agent.get(&url).call().ok()?;

    if response.status().as_u16() != 200 {
        return None;
    }

    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_SKIN_BYTES)
        .read_to_vec()
        .ok()?;

    decode_head_png(&bytes)
}

fn decode_head_png(bytes: &[u8]) -> Option<Image> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));

    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );

    let mut reader = decoder.read_info().ok()?;

    let has_alpha = matches!(
        reader.info().color_type,
        png::ColorType::Rgba | png::ColorType::GrayscaleAlpha
    ) || reader.info().trns.is_some();
    let mut buffer = vec![0u8; reader.output_buffer_size()];

    let info = reader.next_frame(&mut buffer).ok()?;
    let frame = &buffer[..info.buffer_size()];

    let pixels = match info.color_type {
        png::ColorType::Rgba => frame
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&[red, green, blue, alpha]| u32::from_be_bytes([alpha, red, green, blue]))
            .collect::<Vec<_>>(),
        png::ColorType::GrayscaleAlpha => frame
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[lum, alpha]| u32::from_be_bytes([alpha, lum, lum, lum]))
            .collect::<Vec<_>>(),
        _ => return None,
    };

    extract_face(info.width, info.height, &pixels, has_alpha)
}

fn extract_face(width: u32, height: u32, pixels: &[u32], has_alpha: bool) -> Option<Image> {
    let unit = width / 64;
    let size = unit * 8;

    if unit == 0 || height < 16 * unit || pixels.len() != (width * height) as usize {
        return None;
    }

    let texel =
        |[u, v]: [u32; 2], x: u32, y: u32| pixels[((v * unit + y) * width + u * unit + x) as usize];
    let mut face = Vec::with_capacity((size * size) as usize);

    for y in 0..size {
        for x in 0..size {
            let base = texel([8, 8], x, y);
            let pixel = if has_alpha {
                over(base, texel([40, 8], x, y))
            } else {
                0xff00_0000 | (base & 0x00ff_ffff)
            };

            face.push(pixel);
        }
    }

    Image::from_argb(size, size, &face)
}

fn over(base: u32, top: u32) -> u32 {
    let alpha = (top >> 24) as f32 / 255.0;
    let channel = |shift: u32| {
        let below = ((base >> shift) & 0xff) as f32;
        let above = ((top >> shift) & 0xff) as f32;

        ((below + (above - below) * alpha).round() as u32) << shift
    };

    0xff00_0000 | channel(16) | channel(8) | channel(0)
}
