//! Pictures (P9-S3): PNG, JPEG and SVG files kept in the document, named by
//! their content so the same picture is stored once (`media/<name>` in the
//! `.ldg` zip), and the image blocks that show them.

use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::document::Alignment;

/// A picture file's bytes. Cheap to clone. In JSON (the clipboard) it is base64.
#[derive(Clone, PartialEq, Eq)]
pub struct Media(pub Arc<[u8]>);

impl std::fmt::Debug for Media {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Media({} bytes)", self.0.len())
    }
}

impl Media {
    pub fn new(bytes: Vec<u8>) -> Self {
        Media(bytes.into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Svg,
}

impl ImageFormat {
    /// What the bytes are, by their first bytes; `None` for anything else.
    pub fn sniff(b: &[u8]) -> Option<Self> {
        if b.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Some(ImageFormat::Png);
        }
        if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
            return Some(ImageFormat::Jpeg);
        }
        let head = String::from_utf8_lossy(&b[..b.len().min(512)]).to_ascii_lowercase();
        let head = head.trim_start_matches('\u{feff}').trim_start();
        (head.starts_with("<svg") || (head.starts_with("<?xml") && head.contains("<svg"))).then_some(ImageFormat::Svg)
    }

    pub fn ext(self) -> &'static str {
        match self {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Svg => "svg",
        }
    }

    pub fn of_name(name: &str) -> Option<Self> {
        match name.rsplit('.').next()?.to_ascii_lowercase().as_str() {
            "png" => Some(ImageFormat::Png),
            "jpg" | "jpeg" => Some(ImageFormat::Jpeg),
            "svg" => Some(ImageFormat::Svg),
            _ => None,
        }
    }
}

/// The name a picture is stored under: a hash of its bytes and its kind,
/// `"9f86d081884c7d65.png"`. Equal bytes give equal names.
pub fn media_name(bytes: &[u8], format: ImageFormat) -> String {
    // FNV-1a, 64 bits: stable across builds and platforms.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}.{}", format.ext())
}

/// An image block: which picture, how wide (percent of the text width), aligned how.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageSpec {
    pub media: String,
    #[serde(default = "full")]
    pub width_pct: u8,
    #[serde(default = "centre")]
    pub align: Alignment,
    /// Alternative text for screen readers and tagged PDF.
    #[serde(default)]
    pub alt: String,
}

fn full() -> u8 {
    100
}

fn centre() -> Alignment {
    Alignment::Center
}

impl ImageSpec {
    pub fn new(media: impl Into<String>) -> Self {
        Self { media: media.into(), width_pct: 100, align: Alignment::Center, alt: String::new() }
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| B64.iter().position(|&b| b == c).map(|v| v as u32);
    let s: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !s.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    for c in s.chunks(4) {
        let pad = c.iter().rev().take_while(|b| **b == b'=').count();
        let mut n = 0u32;
        for (i, b) in c.iter().enumerate() {
            n |= if *b == b'=' { 0 } else { val(*b)? } << (18 - 6 * i);
        }
        let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(&bytes[..3 - pad]);
    }
    Some(out)
}

impl Serialize for Media {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&b64_encode(&self.0))
    }
}

impl<'de> Deserialize<'de> for Media {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        b64_decode(&s).map(Media::new).ok_or_else(|| serde::de::Error::custom("bad base64"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trips() {
        for n in 0..10 {
            let data: Vec<u8> = (0..n).map(|i| (i * 37) as u8).collect();
            assert_eq!(b64_decode(&b64_encode(&data)).unwrap(), data);
        }
        assert_eq!(b64_encode(b"Man"), "TWFu");
        assert_eq!(b64_encode(b"Ma"), "TWE=");
    }

    #[test]
    fn formats_and_names() {
        assert_eq!(ImageFormat::sniff(b"\x89PNG\r\n\x1a\nxx"), Some(ImageFormat::Png));
        assert_eq!(ImageFormat::sniff(b"<?xml version='1.0'?><svg/>"), Some(ImageFormat::Svg));
        assert_eq!(ImageFormat::sniff(b"GIF89a"), None);
        let a = media_name(b"abc", ImageFormat::Png);
        assert_eq!(a, media_name(b"abc", ImageFormat::Png));
        assert_ne!(a, media_name(b"abd", ImageFormat::Png));
        assert!(a.ends_with(".png"));
    }
}
