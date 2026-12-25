use std::fs::File;
use std::io::Read;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaType {
    Video,
    Image,
}

/// Identifies a file by its contents, not its name. Returns the kind and a safe extension.
pub fn sniff_media(path: &Path) -> std::io::Result<Option<(MediaType, &'static str)>> {
    let mut head = Vec::with_capacity(64);
    File::open(path)?.take(64).read_to_end(&mut head)?;
    Ok(sniff_bytes(&head))
}

fn sniff_bytes(head: &[u8]) -> Option<(MediaType, &'static str)> {
    use MediaType::*;
    if head.len() < 12 {
        return None;
    }
    if &head[4..8] == b"ftyp" {
        return match &head[8..12] {
            b"avif" | b"avis" | b"heic" | b"heix" | b"mif1" => None,
            b"qt  " => Some((Video, "mov")),
            _ => Some((Video, "mp4")),
        };
    }
    match head {
        [0x1A, 0x45, 0xDF, 0xA3, ..] => Some((Video, "webm")),
        [0x89, b'P', b'N', b'G', ..] => Some((Image, "png")),
        [0xFF, 0xD8, 0xFF, ..] => Some((Image, "jpg")),
        [b'B', b'M', ..] => Some((Image, "bmp")),
        [b'G', b'I', b'F', b'8', ..] => Some((Image, "gif")),
        _ if head.starts_with(b"RIFF") && &head[8..12] == b"WEBP" => Some((Image, "webp")),
        _ => None,
    }
}

pub fn dir_size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_content_not_names() {
        assert_eq!(sniff_bytes(b"\0\0\0\x20ftypisom\0\0"), Some((MediaType::Video, "mp4")));
        assert_eq!(sniff_bytes(b"\x1A\x45\xDF\xA3\0\0\0\0\0\0\0\0"), Some((MediaType::Video, "webm")));
        assert_eq!(sniff_bytes(b"RIFF\0\0\0\0WEBPVP8L"), Some((MediaType::Image, "webp")));
        assert_eq!(sniff_bytes(b"MZ\x90\0\x03\0\0\0\x04\0\0\0"), None);
        assert_eq!(sniff_bytes(b"<!DOCTYPE html>"), None);
        assert_eq!(sniff_bytes(b""), None);
    }
}
