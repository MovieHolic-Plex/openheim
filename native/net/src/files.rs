//! The content folder as one message, so that players of a changed server need to install nothing.
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use std::{fs, io::{Read, Write}, path::{Component, Path, PathBuf}};

type Files = Vec<(String, String)>;
/// Largest unpacked content a player accepts.
const MOST: u64 = 64 << 20;

/// Every .json below `dir` with its path, in a fixed order and with the same line ends on every system.
fn gather(dir: &Path) -> Result<Files, String> {
    fn walk(root: &Path, dir: &Path, out: &mut Files) -> std::io::Result<()> {
        for e in fs::read_dir(dir)? {
            let path = e?.path();
            // Whatever tools leave behind is not content.
            if path.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) { continue; }
            if path.is_dir() { walk(root, &path, out)?; }
            else if path.extension().is_some_and(|x| x == "json") {
                let name = path.strip_prefix(root).expect("below the root").iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("/");
                out.push((name, fs::read_to_string(&path)?.replace('\r', "")));
            }
        }
        Ok(())
    }
    let mut files = vec![];
    walk(dir, dir, &mut files).map_err(|e| format!("{}: {e}", dir.display()))?;
    files.sort();
    Ok(files)
}
fn hash(files: &Files) -> u64 {
    files.iter().flat_map(|(n, t)| [n.as_bytes(), &[0], t.as_bytes(), &[0]]).flatten().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3))
}

/// Tells two versions of the content apart.
pub fn fingerprint(dir: &Path) -> Result<u64, String> { gather(dir).map(|f| hash(&f)) }

/// The fingerprint and the packed files.
pub fn pack(dir: &Path) -> Result<(u64, Vec<u8>), String> {
    let files = gather(dir)?;
    let mut gz = GzEncoder::new(vec![], Compression::default());
    gz.write_all(&postcard::to_stdvec(&files).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok((hash(&files), gz.finish().map_err(|e| e.to_string())?))
}

/// Write packed files into a folder of their own below `under`, and return it. They come from a stranger: nothing else is touched.
pub fn unpack(packed: &[u8], under: &Path) -> Result<PathBuf, String> {
    let mut bytes = vec![];
    GzDecoder::new(packed).take(MOST + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MOST { return Err("the server's content is too large".into()); }
    let files: Files = postcard::from_bytes(&bytes).map_err(|e| e.to_string())?;
    let safe = |n: &str| n.ends_with(".json") && !n.contains(['\\', ':', '\0']) && Path::new(n).components().all(|c| matches!(c, Component::Normal(_)));
    if let Some((n, _)) = files.iter().find(|f| !safe(&f.0)) { return Err(format!("the server sent a file with a forbidden name: {n:?}")); }
    let dir = under.join(format!("{:016x}", hash(&files)));
    if dir.exists() { fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?; }
    for (name, text) in &files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().expect("has a folder")).and_then(|()| fs::write(&path, text)).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strangers_cannot_write_elsewhere() {
        let under = std::env::temp_dir().join(format!("openheim-files-{}", std::process::id()));
        let send = |name: &str| {
            let mut gz = GzEncoder::new(vec![], Compression::default());
            gz.write_all(&postcard::to_stdvec(&vec![(name.to_owned(), "{}".to_owned())]).unwrap()).unwrap();
            unpack(&gz.finish().unwrap(), &under)
        };
        for name in ["../a.json", "/a.json", "C:/a.json", "a\\..\\b.json", "a.exe", "x/../../a.json"] { assert!(send(name).is_err(), "{name}"); }
        assert!(send("models/item/a.json").unwrap().join("models/item/a.json").exists());
        fs::remove_dir_all(under).unwrap();
    }
}
