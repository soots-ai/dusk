//! Unpacks a pack's zip in memory: one top folder of plain files with safe names, within the
//! limits. The limits hold for the bytes that really come out, whatever the zip states.

use std::{
    collections::BTreeMap,
    io::{Cursor, Read},
};

use zip::ZipArchive;

use super::Refusal;

const MEGABYTE: u64 = 1_000_000;
pub(super) const MAX_PACKED: u64 = 20 * MEGABYTE;
const MAX_UNPACKED: u64 = 60 * MEGABYTE;
const MAX_FILE: u64 = 2 * MEGABYTE;
/// Unpacked size of all files over the size of the zip.
const MAX_RATIO: u64 = 20;
/// Files, and separately folder entries.
const MAX_FILES: usize = 500;

const ARCHIVE_ENDINGS: [&str; 10] = [
    ".zip", ".jar", ".tar", ".gz", ".tgz", ".bz2", ".xz", ".zst", ".7z", ".rar",
];
const ARCHIVE_STARTS: [&[u8]; 6] = [
    b"PK\x03\x04",
    b"\x1f\x8b",
    b"\xfd7zXZ\x00",
    b"7z\xbc\xaf\x27\x1c",
    b"Rar!\x1a\x07",
    b"\x28\xb5\x2f\xfd",
];

/// The files of the pack, by their path below the top folder.
pub(super) fn unpack(zip: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, Refusal> {
    let size = zip.len() as u64;
    if size > MAX_PACKED {
        return Err(Refusal::new(
            "the zip",
            "is over the limit of 20 MB for the packed size",
        ));
    }
    let broken = |error| Refusal::new("the zip", format!("cannot be read as a zip: {error}"));
    let mut archive = ZipArchive::new(Cursor::new(zip)).map_err(broken)?;
    if archive.has_duplicate_names() {
        return Err(Refusal::new("the zip", "two entries have the same name"));
    }

    // Every name first, so that nothing is unpacked from a zip with an unsafe entry.
    let (mut files, mut folders, mut packed) = (Vec::new(), 0, 0_u64);
    let mut top: Option<String> = None;
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(broken)?;
        let name = String::from_utf8_lossy(entry.name_raw()).into_owned();
        let refuse = |problem: &str| Err(Refusal::new(&name, problem));
        // The kind of file, as a zip made on Unix states it.
        match (entry.external_attributes() >> 16) & 0o170_000 {
            0 | 0o100_000 | 0o040_000 => {}
            0o120_000 => return refuse("is a link, which is not allowed"),
            _ => return refuse("is not a plain file or folder"),
        }
        // The flag in the entry's own header. The one in the directory stops the unpacking below.
        let flags = usize::try_from(entry.header_start())
            .ok()
            .and_then(|at| zip.get(at.checked_add(6)?));
        if flags.is_some_and(|flags| flags & 1 != 0) {
            return refuse("is encrypted, which is not allowed");
        }
        if name.starts_with('/') {
            return refuse("is an absolute path");
        }
        let folder = name.ends_with('/');
        let path = name.strip_suffix('/').unwrap_or(&name);
        if path.split('/').any(|part| part == "..") {
            return refuse("is a path to a parent folder");
        }
        if !path.split('/').all(good_name) {
            return refuse(
                "has a name outside lower case letters, digits, dot, underscore and hyphen",
            );
        }
        let (first, rest) = match path.split_once('/') {
            Some((first, rest)) => (first, Some(rest)),
            None if folder => (path, None),
            None => return refuse("is not inside the top folder of the pack"),
        };
        match &top {
            Some(top) if top != first => {
                return Err(Refusal::new(
                    format!("{first}/"),
                    format!("is a second top folder beside {top}/: a pack has one"),
                ));
            }
            Some(_) => {}
            None => top = Some(first.to_string()),
        }
        packed = packed.saturating_add(entry.compressed_size());
        if folder {
            if entry.size() != 0 {
                return refuse("is a folder with content");
            }
            folders += 1;
        } else if let Some(rest) = rest {
            if ARCHIVE_ENDINGS.iter().any(|ending| rest.ends_with(ending)) {
                return refuse("is a nested archive, which is not allowed");
            }
            files.push((index, rest.to_string()));
        }
        if files.len() > MAX_FILES || folders > MAX_FILES {
            return Err(Refusal::new(
                "the zip",
                "is over the limit of 500 for the number of files",
            ));
        }
    }
    // Entries that do not overlap fit in the zip. Overlapping ones could cost much time.
    if packed > size {
        return Err(Refusal::new("the zip", "has entries that overlap"));
    }

    let mut unpacked = BTreeMap::new();
    let mut total = 0;
    for (index, path) in files {
        let refuse = |problem: String| Refusal::new(&path, problem);
        let mut entry = archive
            .by_index(index)
            .map_err(|error| refuse(format!("cannot be unpacked: {error}")))?;
        let stated = entry.size();
        let mut content = Vec::new();
        (&mut entry)
            .take(MAX_FILE + 1)
            .read_to_end(&mut content)
            .map_err(|error| refuse(format!("cannot be unpacked: {error}")))?;
        let length = content.len() as u64;
        if length > MAX_FILE {
            return Err(refuse(
                "is over the limit of 2 MB for the size of a file".into(),
            ));
        }
        if length != stated {
            return Err(refuse("the size that the zip states is wrong".into()));
        }
        total += length;
        if total > MAX_UNPACKED {
            return Err(Refusal::new(
                "the zip",
                "is over the limit of 60 MB for the unpacked size",
            ));
        }
        if ARCHIVE_STARTS
            .iter()
            .any(|start| content.starts_with(start))
        {
            return Err(refuse("is a nested archive, which is not allowed".into()));
        }
        unpacked.insert(path, content);
    }
    if total > size.saturating_mul(MAX_RATIO) {
        return Err(Refusal::new(
            "the zip",
            "is over the limit of 20 to 1 for the ratio of unpacked to packed size",
        ));
    }
    Ok(unpacked)
}

/// Whether a part of a path is allowed.
fn good_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}
