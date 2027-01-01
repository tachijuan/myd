//! Magic-pattern identification for files whose name says nothing.
//!
//! The preview dispatch decides by extension first — cheap, and right for the
//! overwhelming majority of files. But a name can fail to say its type by
//! absence as well as by wrongness: a photograph downloaded as `photo`, a
//! paper saved as `paper`, a backup saved as `backup`. Answering "Binary
//! file" to all of those hides what the file plainly is to anyone who has
//! ever run `file` on it.
//!
//! The patterns below are the ones `file(1)` keeps in its magic database,
//! trimmed to the types myd has a preview engine for: images, PDFs, and the
//! archive containers. They run as a fallback, on the bounded head the
//! preview reads anyway — every pattern here fits in the first few bytes
//! except the tar marker at offset 257. (An ISO's magic sits at 32769, past
//! the sample; ISO stays extension-only.)

use crate::vfs::archive::format::{ArchiveFormat, Compression};

/// What a file's first bytes say it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detected {
    /// A renderable image, with the extension one of its kind would carry.
    /// The renderer choice and the staged copy a remote file gets both key
    /// off it, exactly as they do for a file whose name ends in it.
    Image(&'static str),
    /// A PDF — paged, so it gets the page count and the paged renderer.
    Pdf,
    /// An archive myd can list, in the same shape the extension decides.
    Archive(ArchiveFormat),
}

/// Identify `head` by its magic patterns, or `None` when the bytes say
/// nothing known.
///
/// `head` is the bounded start of the file, never the whole of it, and a
/// file too small to carry a pattern is simply not identified — a one-byte
/// file is not a PNG because it does not start with the PNG signature.
pub fn identify(head: &[u8]) -> Option<Detected> {
    // --- images ---------------------------------------------------------
    if head.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some(Detected::Image("png"));
    }
    if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(Detected::Image("jpg"));
    }
    if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        return Some(Detected::Image("gif"));
    }
    // "BM" alone is a weak pattern — a text file can start with those two
    // bytes. The size field at offset 2 confirms it the way `file(1)` does:
    // every BMP under 16 MB has a NUL there (the size does not reach the
    // high bytes), and no text does.
    if head.len() >= 6 && head.starts_with(b"BM") && head[2..6].contains(&0) {
        return Some(Detected::Image("bmp"));
    }
    if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        return Some(Detected::Image("webp"));
    }
    // Little- and big-endian TIFF mark themselves with the byte order and
    // the magic 42.
    if head.starts_with(&[0x49, 0x49, 0x2A, 0x00]) || head.starts_with(&[0x4D, 0x4D, 0x00, 0x2A]) {
        return Some(Detected::Image("tiff"));
    }
    if head.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return Some(Detected::Image("ico"));
    }
    // HEIF family: the container advertises its brand at offset 8. The
    // extension set knows `heic` and nothing else of the family, so every
    // HEIF brand borrows that one; `avif` is left out for the same reason
    // `.avif` is not an image extension here.
    if head.len() >= 12 && &head[4..8] == b"ftyp" {
        const HEIF_BRANDS: [&[u8]; 10] = [
            b"heic", b"heix", b"hevc", b"hevx", b"heim", b"heis", b"hevm", b"hevs", b"mif1",
            b"msf1",
        ];
        if HEIF_BRANDS.contains(&&head[8..12]) {
            return Some(Detected::Image("heic"));
        }
    }
    // SVG is text, so it would otherwise preview as source. It is
    // recognised only at the start — after a BOM, whitespace or an XML
    // declaration — so a web page that merely embeds an `<svg>` is not
    // mistaken for one.
    if svg_at_start(head) {
        return Some(Detected::Image("svg"));
    }

    // --- PDF ------------------------------------------------------------
    if head.starts_with(b"%PDF-") {
        return Some(Detected::Pdf);
    }

    // --- archives -------------------------------------------------------
    // The zip/rar/7z signatures, shared with the extension path's correction
    // so the two can never disagree about what a container is.
    if let Some(format) = crate::vfs::archive::format::sniff_format(head) {
        return Some(Detected::Archive(format));
    }
    // GNU tar marks itself at a fixed offset; this is how `file(1)` finds it
    // too. An uncompressed tar has no earlier bytes to go on.
    if head.len() > 262 && &head[257..262] == b"ustar" {
        return Some(Detected::Archive(ArchiveFormat::Tar));
    }
    if head.starts_with(&[0x1F, 0x8B]) {
        return Some(Detected::Archive(ArchiveFormat::Single(Compression::Gzip)));
    }
    if head.len() >= 4
        && head[0] == b'B'
        && head[1] == b'Z'
        && head[2] == b'h'
        && (b'1'..=b'9').contains(&head[3])
    {
        return Some(Detected::Archive(ArchiveFormat::Single(Compression::Bzip2)));
    }
    if head.starts_with(&[0xFD, b'7', b'z', b'X', b'Z', 0x00]) {
        return Some(Detected::Archive(ArchiveFormat::Single(Compression::Xz)));
    }
    if head.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) {
        return Some(Detected::Archive(ArchiveFormat::Single(Compression::Zstd)));
    }

    None
}

/// Whether an SVG starts the file, after a BOM, whitespace or an XML
/// declaration.
fn svg_at_start(head: &[u8]) -> bool {
    let mut s = skip_leading(head);
    if s.starts_with(b"<?xml") {
        // The declaration ends at "?>"; whatever follows is what decides.
        match s.windows(2).position(|w| w == b"?>") {
            Some(end) => s = skip_leading(&s[end + 2..]),
            None => return false,
        }
    }
    s.starts_with(b"<svg")
}

/// Skip a UTF-8 BOM and any leading whitespace, repeatedly: an XML
/// declaration may itself sit behind both.
fn skip_leading(head: &[u8]) -> &[u8] {
    let mut s = head;
    loop {
        if let Some(rest) = s.strip_prefix(&[0xEF, 0xBB, 0xBF][..]) {
            s = rest;
            continue;
        }
        let start = s
            .iter()
            .position(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
            .unwrap_or(s.len());
        if start == 0 {
            return s;
        }
        s = &s[start..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_image_signatures_are_recognised() {
        assert!(matches!(
            identify(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
            Some(Detected::Image("png"))
        ));
        assert!(matches!(
            identify(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some(Detected::Image("jpg"))
        ));
        assert!(matches!(
            identify(b"GIF89a...."),
            Some(Detected::Image("gif"))
        ));
        assert!(matches!(
            identify(b"BM\x36\x00\x00\x00...."),
            Some(Detected::Image("bmp"))
        ));
        assert!(matches!(
            identify(b"RIFF....WEBPVP8 "),
            Some(Detected::Image("webp"))
        ));
        assert!(matches!(
            identify(&[0x49, 0x49, 0x2A, 0x00]),
            Some(Detected::Image("tiff"))
        ));
        assert!(matches!(
            identify(&[0x4D, 0x4D, 0x00, 0x2A]),
            Some(Detected::Image("tiff"))
        ));
        assert!(matches!(
            identify(&[0x00, 0x00, 0x01, 0x00]),
            Some(Detected::Image("ico"))
        ));
    }

    #[test]
    fn the_heif_family_is_recognised_by_brand() {
        let mut head = b"....ftypheic....".to_vec();
        head[8..12].copy_from_slice(b"heic");
        assert!(matches!(identify(&head), Some(Detected::Image("heic"))));

        // A brand outside the family — an MP4's, say — is not an image here.
        let mut mp4 = b"....ftypisom....".to_vec();
        mp4[8..12].copy_from_slice(b"isom");
        assert_eq!(identify(&mp4), None);
    }

    #[test]
    fn a_pdf_is_recognised() {
        assert!(matches!(identify(b"%PDF-1.7...."), Some(Detected::Pdf)));
    }

    #[test]
    fn an_svg_is_recognised_only_at_the_start() {
        assert!(matches!(
            identify(b"<svg xmlns=..."),
            Some(Detected::Image("svg"))
        ));
        assert!(matches!(
            identify(b"\xEF\xBB\xBF<svg xmlns=..."),
            Some(Detected::Image("svg"))
        ));
        assert!(matches!(
            identify(b"<?xml version=\"1.0\"?>\n<svg xmlns=..."),
            Some(Detected::Image("svg"))
        ));
        // A web page is text, not a drawing: the <svg> sits inside it.
        assert_eq!(
            identify(b"<!DOCTYPE html><html><body><svg x></body></html>"),
            None
        );
        // Nor is XHTML an SVG, even behind its XML declaration.
        assert_eq!(
            identify(b"<?xml version=\"1.0\"?><!DOCTYPE html><html/>"),
            None
        );
    }

    #[test]
    fn the_archive_signatures_are_recognised() {
        assert!(matches!(
            identify(b"PK\x03\x04...."),
            Some(Detected::Archive(ArchiveFormat::Zip))
        ));
        assert!(matches!(
            identify(b"Rar!\x1a\x07\x00...."),
            Some(Detected::Archive(ArchiveFormat::Rar))
        ));
        assert!(matches!(
            identify(b"7z\xbc\xaf\x27\x1c...."),
            Some(Detected::Archive(ArchiveFormat::SevenZ))
        ));

        // The tar marker sits at offset 257, not at the start.
        let mut tar = vec![0u8; 512];
        tar[257..262].copy_from_slice(b"ustar");
        assert!(matches!(
            identify(&tar),
            Some(Detected::Archive(ArchiveFormat::Tar))
        ));

        assert!(matches!(
            identify(&[0x1F, 0x8B, 0x08]),
            Some(Detected::Archive(ArchiveFormat::Single(Compression::Gzip)))
        ));
        assert!(matches!(
            identify(b"BZh9...."),
            Some(Detected::Archive(ArchiveFormat::Single(Compression::Bzip2)))
        ));
        assert!(matches!(
            identify(&[0xFD, b'7', b'z', b'X', b'Z', 0x00]),
            Some(Detected::Archive(ArchiveFormat::Single(Compression::Xz)))
        ));
        assert!(matches!(
            identify(&[0x28, 0xB5, 0x2F, 0xFD]),
            Some(Detected::Archive(ArchiveFormat::Single(Compression::Zstd)))
        ));
    }

    #[test]
    fn ordinary_bytes_are_not_identified() {
        assert_eq!(identify(b"fn main() {}\n"), None);
        assert_eq!(identify(b""), None);
        // An ELF executable: a binary, but not one myd previews.
        assert_eq!(identify(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0]), None);
        // Too short to carry any pattern.
        assert_eq!(identify(&[0x89, b'P']), None);
        // A text file that happens to start with "BM": the weak pattern
        // must not claim it, because its size field is all printable.
        assert_eq!(identify(b"BM6 42 is the answer...."), None);
    }
}
