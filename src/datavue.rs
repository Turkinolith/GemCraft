//! Bounded read-only DataVue index/library reader. Never modifies a collection.
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};
#[derive(Clone, Debug)]
pub struct Member {
    pub path: PathBuf,
    pub offset: u64,
    pub length: usize,
    pub filename: String,
}
#[derive(Clone, Debug)]
pub struct Entry {
    pub code: String,
    pub title: String,
    pub fields: BTreeMap<String, String>,
    pub filename: String,
    pub member: Option<Member>,
}
impl Entry {
    pub fn matches(&self, query: &str) -> bool {
        let text = format!(
            "{} {} {} {}",
            self.code,
            self.title,
            self.filename,
            self.fields.values().cloned().collect::<Vec<_>>().join(" ")
        )
        .to_lowercase();
        query
            .to_lowercase()
            .split_whitespace()
            .all(|s| text.contains(s))
    }
}
pub struct Collection {
    pub root: PathBuf,
    pub entries: Vec<Entry>,
    pub notes: Vec<String>,
}
fn u16_at(b: &[u8], i: usize) -> Result<u16, String> {
    Ok(u16::from_le_bytes(
        b.get(i..i + 2)
            .ok_or("Truncated DataVue header")?
            .try_into()
            .unwrap(),
    ))
}
fn u32_at(b: &[u8], i: usize) -> Result<u32, String> {
    Ok(u32::from_le_bytes(
        b.get(i..i + 4)
            .ok_or("Truncated DataVue header")?
            .try_into()
            .unwrap(),
    ))
}
fn text(b: &[u8]) -> String {
    b.iter()
        .take_while(|b| **b != 0)
        .map(|b| if *b < 32 { ' ' } else { char::from(*b) })
        .collect::<String>()
        .trim()
        .to_string()
}
fn field<'a>(f: &'a BTreeMap<String, String>, names: &[&str]) -> Option<&'a str> {
    names.iter().find_map(|n| f.get(*n).map(String::as_str))
}
pub fn index(bytes: &[u8]) -> Result<Vec<Entry>, String> {
    if bytes.len() > 64 * 1024 * 1024 {
        return Err("DataVue index exceeds 64 MiB".into());
    }
    let header = u16_at(bytes, 8)? as usize;
    let stride = u16_at(bytes, 10)? as usize;
    let count = u32_at(bytes, 4)? as usize;
    let standard = header >= 33
        && header <= bytes.len()
        && (header - 33).is_multiple_of(32)
        && bytes[header - 1] == 13
        && stride > 1;
    let (header, stride, count) = if standard {
        (header, stride, count)
    } else {
        if bytes.len() < 0x236 {
            return Err("Unsupported DataVue DBF header".into());
        }
        (0x236, 0xd4, (bytes.len() - 0x236) / 0xd4)
    };
    if count > 100_000
        || header
            .checked_add(count.checked_mul(stride).ok_or("Index overflow")?)
            .is_none_or(|end| end > bytes.len())
    {
        return Err("Truncated or excessive DataVue records".into());
    }
    let mut descriptors = vec![];
    let mut pos = 1usize;
    if standard {
        if (header - 33) / 32 > 128 {
            return Err("DataVue index has too many DBF fields".into());
        }
        for desc in bytes[32..header - 1].as_chunks::<32>().0.iter() {
            let width = desc[16] as usize;
            if width == 0 || pos + width > stride {
                return Err("Invalid DBF field width".into());
            }
            descriptors.push((text(&desc[..11]).to_ascii_uppercase(), pos, width));
            pos += width;
        }
    }
    let mut result = vec![];
    for r in bytes[header..header + count * stride].chunks_exact(stride) {
        if standard && r[0] == b'*' {
            continue;
        }
        let mut fields = BTreeMap::new();
        for (n, p, l) in &descriptors {
            fields.insert(n.clone(), text(&r[*p..p + l]));
        }
        let native = (!standard || stride == 0xd4) && r.len() >= 0x92;
        let code = field(&fields, &["CODE", "NUMBER", "DESIGN_NO", "DESIGNNUM", "ID"])
            .map(str::to_string)
            .unwrap_or_else(|| if native { text(&r[..8]) } else { String::new() });
        let title = field(&fields, &["TITLE", "NAME", "DESIGN", "DESIGNNAME"])
            .map(str::to_string)
            .unwrap_or_else(|| {
                if native {
                    text(&r[8..40])
                } else {
                    String::new()
                }
            });
        if !standard
            && !(code.is_ascii()
                && code.len() >= 6
                && code.as_bytes()[2] == b'.'
                && code[..2].bytes().all(|b| b.is_ascii_digit())
                && code[3..].bytes().all(|b| b.is_ascii_digit()))
        {
            continue;
        }
        let filename = field(&fields, &["FILENAME", "FILE", "ASCFILE"])
            .map(str::to_string)
            .unwrap_or_else(|| {
                if native {
                    text(&r[0x88..0x92])
                } else {
                    String::new()
                }
            });
        if !code.is_empty() || !title.is_empty() {
            result.push(Entry {
                code,
                title,
                filename,
                fields,
                member: None,
            });
        }
    }
    if result.is_empty() {
        return Err("No supported design records found in this DBF index".into());
    }
    Ok(result)
}
fn bounded(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    crate::file_access::read_path(path, max, "Collection file is too large")
}
pub fn directory(path: &Path) -> Result<Vec<Member>, String> {
    let mut f = crate::file_access::open_regular(path).map_err(|e| e.to_string())?;
    let size = f.metadata().map_err(|e| e.to_string())?.len();
    if !(10..=512 * 1024 * 1024).contains(&size) {
        return Err("STO library size is unsupported".into());
    }
    let mut h = [0u8; 10];
    f.read_exact(&mut h).map_err(|e| e.to_string())?;
    let offset = u32_at(&h, 6)? as u64;
    if offset.checked_add(12).is_none_or(|end| end > size) {
        return Err("STO directory offset is outside file".into());
    }
    f.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
    let mut h = [0u8; 12];
    f.read_exact(&mut h).map_err(|e| e.to_string())?;
    let count = u16_at(&h, 10)?;
    let mut out = vec![];
    for _ in 0..count {
        let mut h = [0u8; 18];
        f.read_exact(&mut h).map_err(|e| e.to_string())?;
        let p = u32_at(&h, 0)? as u64;
        let length = u16_at(&h, 4)? as usize;
        let n = u16_at(&h, 16)? as usize;
        if n == 0 || n > 255 || p.checked_add(length as u64).is_none_or(|end| end > size) {
            return Err("Invalid STO member bounds".into());
        }
        let mut name = vec![0; n];
        f.read_exact(&mut name).map_err(|e| e.to_string())?;
        let filename = text(&name);
        if filename.to_ascii_lowercase().ends_with(".asc") {
            out.push(Member {
                path: path.to_path_buf(),
                offset: p,
                length,
                filename,
            });
        }
    }
    Ok(out)
}
fn key(s: &str) -> String {
    s.trim()
        .rsplit_once('.')
        .map_or(s, |(stem, _)| stem)
        .trim()
        .to_ascii_uppercase()
}
fn mark_match(map: &mut BTreeMap<String, Option<usize>>, alias: &str, index: usize) {
    if !alias.is_empty() {
        map.entry(alias.into())
            .and_modify(|current| {
                if *current != Some(index) {
                    *current = None;
                }
            })
            .or_insert(Some(index));
    }
}
pub fn open(root: &Path) -> Result<Collection, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let files = fs::read_dir(&root)
        .map_err(|e| e.to_string())?
        .take(4097)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    if files.len() > 4096 {
        return Err("Collection folder has more than 4096 entries".into());
    }
    let index_path = files
        .iter()
        .find(|p| {
            p.file_type().is_ok_and(|t| t.is_file())
                && p.file_name().eq_ignore_ascii_case("DLIST.DBF")
        })
        .ok_or("Choose the folder containing DLIST.DBF")?
        .path();
    let mut entries = index(&bounded(&index_path, 64 * 1024 * 1024)?)?;
    let mut notes = vec![];
    let mut members = vec![];
    let mut libraries = files
        .iter()
        .filter(|p| {
            p.file_type().is_ok_and(|t| t.is_file())
                && p.path()
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("sto"))
        })
        .map(|p| p.path())
        .collect::<Vec<_>>();
    libraries.sort();
    if libraries.len() > 32 {
        return Err("Collection has more than 32 STO libraries".into());
    }
    for path in libraries {
        match directory(&path) {
            Ok(m) => {
                if members.len() + m.len() > 100_000 {
                    return Err("Too many STO members".into());
                }
                members.extend(m);
            }
            Err(e) => notes.push(format!(
                "{}: {e}",
                path.file_name().unwrap_or_default().to_string_lossy()
            )),
        }
    }
    // Track ambiguity once per alias so repeated DBF rows cannot multiply the work.
    let mut by_name = BTreeMap::new();
    let mut by_code = BTreeMap::new();
    for (i, m) in members.iter().enumerate() {
        let k = key(&m.filename);
        let s = k.strip_suffix('W').unwrap_or(&k);
        mark_match(&mut by_name, s, i);
        if let Some(short) = s.get(2..) {
            mark_match(&mut by_name, short, i);
        }
        if s.is_ascii() && s.len() >= 5 {
            mark_match(&mut by_code, &format!("{}.{}", &s[..2], &s[4..]), i);
        }
    }
    for e in &mut entries {
        let name = by_name.get(&key(&e.filename)).copied();
        let code = by_code.get(&e.code.to_ascii_uppercase()).copied();
        let matched = match (name, code) {
            (Some(Some(a)), Some(Some(b))) if a == b => Some(a),
            (Some(Some(i)), None) | (None, Some(Some(i))) => Some(i),
            _ => None,
        };
        if let Some(i) = matched {
            e.member = Some(members[i].clone());
        }
    }
    let available = entries.iter().filter(|e| e.member.is_some()).count();
    notes.push(format!("{} index records; {available} linked ASC designs. Unlinked or ambiguous records stay unavailable.",entries.len()));
    Ok(Collection {
        root,
        entries,
        notes,
    })
}
pub fn read(member: &Member) -> Result<Vec<u8>, String> {
    if member.length == 0 || member.length > 65535 {
        return Err("Unsupported ASC member length".into());
    }
    let mut file = crate::file_access::open_regular(&member.path).map_err(|e| e.to_string())?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    if member
        .offset
        .checked_add(member.length as u64)
        .is_none_or(|end| end > size)
    {
        return Err("Collection library changed or was truncated".into());
    }
    file.seek(SeekFrom::Start(member.offset))
        .map_err(|e| e.to_string())?;
    let mut bytes = vec![0; member.length];
    file.read_exact(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_member_alias_is_ambiguous() {
        let mut matches = BTreeMap::new();
        mark_match(&mut matches, "ROUND", 0);
        mark_match(&mut matches, "ROUND", 0);
        assert_eq!(matches.get("ROUND"), Some(&Some(0)));
        mark_match(&mut matches, "ROUND", 1);
        mark_match(&mut matches, "ROUND", 0);
        assert_eq!(matches.get("ROUND"), Some(&None));
    }
    #[test]
    fn native_index_and_bounded_sto() {
        let root = std::env::temp_dir().join(format!("gemcraft-datavue-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let mut dbf = vec![0; 0x236 + 0xd4];
        dbf[0x236..0x23c].copy_from_slice(b"01.001");
        dbf[0x23e..0x242].copy_from_slice(b"Test");
        dbf[0x2be..0x2c3].copy_from_slice(b"01001");
        fs::write(root.join("DLIST.DBF"), dbf).unwrap();
        let payload = include_bytes!("../tests/fixtures/interchange/off_tooth.asc");
        let dir = 10 + payload.len();
        let mut sto = vec![0; dir + 12];
        sto[6..10].copy_from_slice(&(dir as u32).to_le_bytes());
        sto[10..dir].copy_from_slice(payload);
        sto[dir + 10..dir + 12].copy_from_slice(&1u16.to_le_bytes());
        let mut h = [0; 18];
        h[..4].copy_from_slice(&10u32.to_le_bytes());
        h[4..6].copy_from_slice(&(payload.len() as u16).to_le_bytes());
        h[16..18].copy_from_slice(&11u16.to_le_bytes());
        sto.extend(h);
        sto.extend(b"GA01001.ASC");
        fs::write(root.join("GASC0101.STO"), &sto).unwrap();
        let c = open(&root).unwrap();
        assert_eq!(c.entries.len(), 1);
        assert!(c.entries[0].matches("test 01.001"));
        assert_eq!(
            read(c.entries[0].member.as_ref().unwrap()).unwrap(),
            payload
        );
        assert!(crate::imports::from_bytes("asc", "test.asc", payload).is_ok());
        sto[6..10].copy_from_slice(&u32::MAX.to_le_bytes());
        fs::write(root.join("bad.sto"), sto).unwrap();
        assert!(directory(&root.join("bad.sto")).is_err());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn bad_index_is_rejected() {
        for b in [vec![], vec![0; 12], vec![255; 600]] {
            assert!(index(&b).is_err());
        }
    }
}
