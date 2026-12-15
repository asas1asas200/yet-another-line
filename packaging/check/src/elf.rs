//! The little of ELF the checks need, read from a program's or library's dynamic section the way
//! the dynamic loader reads it: the libraries it needs, and the symbol versions it requires from
//! them. Only 64-bit little-endian files are read, the only kind an x86_64 AppImage carries.

use std::fmt;

/// One version a file requires, such as `GLIBC_2.34` from `libc.so.6`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Required {
    /// The library it is required from.
    pub library: String,
    /// The version's name.
    pub version: String,
}

/// Why a file that starts as ELF does could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Malformed(pub String);

impl fmt::Display for Malformed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

const MAGIC: &[u8] = b"\x7fELF";
const CLASS_64: u8 = 2;
const LITTLE_ENDIAN: u8 = 1;
const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const DT_NULL: u64 = 0;
const DT_NEEDED: u64 = 1;
const DT_STRTAB: u64 = 5;
const DT_STRSZ: u64 = 10;
const DT_VERNEED: u64 = 0x6fff_fffe;
const DT_VERNEEDNUM: u64 = 0x6fff_ffff;

/// Whether `bytes` start as an ELF file does.
pub fn is_elf(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

fn bad(what: &str) -> Malformed {
    Malformed(what.to_owned())
}

fn u16_at(bytes: &[u8], at: u64) -> Result<u16, Malformed> {
    let at = usize::try_from(at).map_err(|_| bad("an offset beyond the file"))?;
    let raw = bytes
        .get(at..at + 2)
        .ok_or_else(|| bad("an offset beyond the file"))?;
    Ok(u16::from_le_bytes([raw[0], raw[1]]))
}

fn u32_at(bytes: &[u8], at: u64) -> Result<u32, Malformed> {
    let at = usize::try_from(at).map_err(|_| bad("an offset beyond the file"))?;
    let raw = bytes
        .get(at..at + 4)
        .ok_or_else(|| bad("an offset beyond the file"))?;
    Ok(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
}

fn u64_at(bytes: &[u8], at: u64) -> Result<u64, Malformed> {
    let at = usize::try_from(at).map_err(|_| bad("an offset beyond the file"))?;
    let raw = bytes
        .get(at..at + 8)
        .ok_or_else(|| bad("an offset beyond the file"))?;
    let mut word = [0; 8];
    word.copy_from_slice(raw);
    Ok(u64::from_le_bytes(word))
}

/// A segment the loader maps from the file.
struct Load {
    offset: u64,
    vaddr: u64,
    filesz: u64,
}

/// The file offset of address `addr`, through the segment that maps it.
fn offset_of(loads: &[Load], addr: u64) -> Result<u64, Malformed> {
    loads
        .iter()
        .find(|l| addr >= l.vaddr && addr - l.vaddr < l.filesz)
        .map(|l| addr - l.vaddr + l.offset)
        .ok_or_else(|| bad("an address that no segment maps"))
}

/// The NUL-terminated string at `at` in the string table at `table` of `size` bytes.
fn string_at(bytes: &[u8], table: u64, size: u64, at: u32) -> Result<String, Malformed> {
    if u64::from(at) >= size {
        return Err(bad("a name outside the string table"));
    }
    let start =
        usize::try_from(table + u64::from(at)).map_err(|_| bad("a name beyond the file"))?;
    let end = usize::try_from(table + size)
        .map_err(|_| bad("a name beyond the file"))?
        .min(bytes.len());
    let rest = bytes
        .get(start..end)
        .ok_or_else(|| bad("a name beyond the file"))?;
    let len = rest
        .iter()
        .position(|b| *b == 0)
        .ok_or_else(|| bad("a name without its end"))?;
    Ok(String::from_utf8_lossy(&rest[..len]).into_owned())
}

/// What the dynamic loader reads of a file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dynamic {
    /// The libraries it needs, by the names it asks for them (`DT_NEEDED`).
    pub needed: Vec<String>,
    /// The symbol versions it requires from them.
    pub required: Vec<Required>,
}

/// The versions an ELF file requires, from its dynamic section: none for a file without one, such
/// as a static program. `Ok(None)` when `bytes` are not ELF at all.
pub fn required_versions(bytes: &[u8]) -> Result<Option<Vec<Required>>, Malformed> {
    Ok(dynamic(bytes)?.map(|d| d.required))
}

/// What the dynamic loader reads of an ELF file: nothing for a file without a dynamic section,
/// such as a static program. `Ok(None)` when `bytes` are not ELF at all.
pub fn dynamic(bytes: &[u8]) -> Result<Option<Dynamic>, Malformed> {
    if !is_elf(bytes) {
        return Ok(None);
    }
    if bytes.len() < 64 {
        return Err(bad("a header cut short"));
    }
    if bytes[4] != CLASS_64 || bytes[5] != LITTLE_ENDIAN {
        return Err(bad("not a 64-bit little-endian ELF file"));
    }
    let phoff = u64_at(bytes, 0x20)?;
    let phentsize = u64::from(u16_at(bytes, 0x36)?);
    let phnum = u64::from(u16_at(bytes, 0x38)?);
    if phnum > 0 && phentsize < 56 {
        return Err(bad("program headers too small"));
    }
    let mut loads = Vec::new();
    let mut dynamic = None;
    for i in 0..phnum {
        let header = phoff + i * phentsize;
        let kind = u32_at(bytes, header)?;
        let offset = u64_at(bytes, header + 8)?;
        let vaddr = u64_at(bytes, header + 16)?;
        let filesz = u64_at(bytes, header + 32)?;
        match kind {
            PT_LOAD => loads.push(Load {
                offset,
                vaddr,
                filesz,
            }),
            PT_DYNAMIC => dynamic = Some((offset, filesz)),
            _ => {}
        }
    }
    let Some((dyn_offset, dyn_size)) = dynamic else {
        return Ok(Some(Dynamic::default()));
    };
    let (mut strtab, mut strsz, mut verneed, mut verneednum) = (None, None, None, None);
    let mut needed_at = Vec::new();
    let mut entry = dyn_offset;
    while entry + 16 <= dyn_offset + dyn_size {
        let tag = u64_at(bytes, entry)?;
        let value = u64_at(bytes, entry + 8)?;
        match tag {
            DT_NULL => break,
            DT_NEEDED => needed_at.push(value),
            DT_STRTAB => strtab = Some(value),
            DT_STRSZ => strsz = Some(value),
            DT_VERNEED => verneed = Some(value),
            DT_VERNEEDNUM => verneednum = Some(value),
            _ => {}
        }
        entry += 16;
    }
    let mut found = Dynamic::default();
    if needed_at.is_empty() && verneednum.is_none_or(|n| n == 0) {
        return Ok(Some(found));
    }
    let table = offset_of(
        &loads,
        strtab.ok_or_else(|| bad("names without a string table"))?,
    )?;
    let size = strsz.ok_or_else(|| bad("a string table without its size"))?;
    for at in needed_at {
        let at = u32::try_from(at).map_err(|_| bad("a name outside the string table"))?;
        found.needed.push(string_at(bytes, table, size, at)?);
    }
    let (Some(verneed), Some(count @ 1..)) = (verneed, verneednum) else {
        return Ok(Some(found));
    };
    let mut need = offset_of(&loads, verneed)?;
    for _ in 0..count {
        let auxes = u16_at(bytes, need + 2)?;
        let library = string_at(bytes, table, size, u32_at(bytes, need + 4)?)?;
        let mut aux = need + u64::from(u32_at(bytes, need + 8)?);
        for _ in 0..auxes {
            let version = string_at(bytes, table, size, u32_at(bytes, aux + 8)?)?;
            found.required.push(Required {
                library: library.clone(),
                version,
            });
            let next = u32_at(bytes, aux + 12)?;
            if next == 0 {
                break;
            }
            aux += u64::from(next);
        }
        let next = u32_at(bytes, need + 12)?;
        if next == 0 {
            break;
        }
        need += u64::from(next);
    }
    Ok(Some(found))
}

/// Writes ELF files for tests: a program that requires `versions` (library, version) and nothing
/// else, laid out as a linker would, with one segment mapping the whole file.
#[cfg(test)]
pub(crate) fn test_elf(versions: &[(&str, &str)]) -> Vec<u8> {
    const BASE: u64 = 0x40_0000;
    // The string table: every name once.
    let mut strings = vec![0u8];
    let mut name_at = std::collections::HashMap::new();
    for (library, version) in versions {
        for name in [*library, *version] {
            name_at.entry(name).or_insert_with(|| {
                let at = strings.len() as u32;
                strings.extend_from_slice(name.as_bytes());
                strings.push(0);
                at
            });
        }
    }
    // The libraries in order of first mention, each with its versions.
    let mut libraries: Vec<(&str, Vec<&str>)> = Vec::new();
    for (library, version) in versions {
        match libraries.iter_mut().find(|(l, _)| l == library) {
            Some((_, list)) => list.push(version),
            None => libraries.push((library, vec![version])),
        }
    }
    let mut verneed = Vec::new();
    for (i, (library, list)) in libraries.iter().enumerate() {
        let size = 16 + 16 * list.len() as u32;
        let next = if i + 1 == libraries.len() { 0 } else { size };
        verneed.extend_from_slice(&1u16.to_le_bytes());
        verneed.extend_from_slice(&(list.len() as u16).to_le_bytes());
        verneed.extend_from_slice(&name_at[library].to_le_bytes());
        verneed.extend_from_slice(&16u32.to_le_bytes());
        verneed.extend_from_slice(&next.to_le_bytes());
        for (j, version) in list.iter().enumerate() {
            let next: u32 = if j + 1 == list.len() { 0 } else { 16 };
            verneed.extend_from_slice(&0u32.to_le_bytes());
            verneed.extend_from_slice(&0u16.to_le_bytes());
            verneed.extend_from_slice(&0u16.to_le_bytes());
            verneed.extend_from_slice(&name_at[version].to_le_bytes());
            verneed.extend_from_slice(&next.to_le_bytes());
        }
    }
    let phoff = 64u64;
    let dyn_at = phoff + 2 * 56;
    let dynamic_len = (libraries.len() as u64 + if libraries.is_empty() { 3 } else { 5 }) * 16;
    let str_at = dyn_at + dynamic_len;
    let need_at = str_at + strings.len() as u64;
    let total = need_at + verneed.len() as u64;
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&[CLASS_64, LITTLE_ENDIAN, 1, 0]);
    out.resize(16, 0);
    out.extend_from_slice(&3u16.to_le_bytes()); // a shared object, as programs are built
    out.extend_from_slice(&62u16.to_le_bytes()); // x86_64
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&BASE.to_le_bytes()); // entry
    out.extend_from_slice(&phoff.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes()); // no section headers
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&64u16.to_le_bytes());
    out.extend_from_slice(&56u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&[0; 6]);
    let mut header = |kind: u32, offset: u64, size: u64| {
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&4u32.to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&(BASE + offset).to_le_bytes());
        out.extend_from_slice(&(BASE + offset).to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&0x1000u64.to_le_bytes());
    };
    header(PT_LOAD, 0, total);
    header(PT_DYNAMIC, dyn_at, dynamic_len);
    // Each library is needed; a file that requires no versions has no table of them, as a linker
    // leaves it out.
    let mut entries: Vec<(u64, u64)> = libraries
        .iter()
        .map(|(library, _)| (DT_NEEDED, u64::from(name_at[library])))
        .collect();
    entries.push((DT_STRTAB, BASE + str_at));
    entries.push((DT_STRSZ, strings.len() as u64));
    if !libraries.is_empty() {
        entries.push((DT_VERNEED, BASE + need_at));
        entries.push((DT_VERNEEDNUM, libraries.len() as u64));
    }
    entries.push((DT_NULL, 0));
    for (tag, value) in entries {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&strings);
    out.extend_from_slice(&verneed);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn versions(bytes: &[u8]) -> Vec<(String, String)> {
        required_versions(bytes)
            .unwrap()
            .unwrap()
            .into_iter()
            .map(|r| (r.library, r.version))
            .collect()
    }

    #[test]
    fn the_versions_a_file_requires_are_read_library_by_library() {
        let file = test_elf(&[
            ("libc.so.6", "GLIBC_2.2.5"),
            ("libgcc_s.so.1", "GCC_3.0"),
            ("libc.so.6", "GLIBC_2.34"),
        ]);
        assert_eq!(
            versions(&file),
            [
                ("libc.so.6".into(), "GLIBC_2.2.5".into()),
                ("libc.so.6".into(), "GLIBC_2.34".into()),
                ("libgcc_s.so.1".into(), "GCC_3.0".into()),
            ]
        );
    }

    #[test]
    fn the_libraries_a_file_needs_are_read_in_order() {
        let file = test_elf(&[("libgtk-3.so.0", "V"), ("libc.so.6", "GLIBC_2.34")]);
        let read = dynamic(&file).unwrap().unwrap();
        assert_eq!(read.needed, ["libgtk-3.so.0", "libc.so.6"]);
    }

    #[test]
    fn a_file_without_requirements_requires_nothing() {
        assert_eq!(versions(&test_elf(&[])), Vec::new());
    }

    #[test]
    fn what_is_not_elf_is_left_alone_and_broken_elf_is_reported() {
        assert_eq!(required_versions(b"#!/bin/sh\n").unwrap(), None);
        assert!(required_versions(b"\x7fELF\x02\x01").is_err());
        let mut thirty_two = test_elf(&[]);
        thirty_two[4] = 1;
        assert!(required_versions(&thirty_two).is_err());
        let whole = test_elf(&[("libc.so.6", "GLIBC_2.34")]);
        assert!(required_versions(&whole[..whole.len() - 8]).is_err());
    }

    /// The programs this check runs on in the check container are real ELF files: they need
    /// glibc, and at least its 2.2.5 version, which every x86_64 program does.
    #[test]
    fn a_real_program_requires_glibc() {
        let bytes = std::fs::read("/bin/sh").expect("a shell");
        let found = versions(&bytes);
        assert!(
            found
                .iter()
                .any(|(l, v)| l == "libc.so.6" && v.starts_with("GLIBC_2.")),
            "{found:?}"
        );
    }
}
