//! Files. On a desktop this is std::fs. A browser has none, so there they are kept in
//! the page's localStorage (about 5 MB in all, which is plenty for settings, waypoints,
//! creations and a world's changes): the same calls, over a map loaded on first use.

#[cfg(not(target_arch = "wasm32"))]
pub use std::fs::*;

/// Whether anything is at `p` (a file or a folder).
#[cfg(not(target_arch = "wasm32"))]
pub fn exists(p: impl AsRef<std::path::Path>) -> bool {
    p.as_ref().exists()
}
#[cfg(not(target_arch = "wasm32"))]
pub fn is_dir(p: impl AsRef<std::path::Path>) -> bool {
    p.as_ref().is_dir()
}
#[cfg(not(target_arch = "wasm32"))]
pub fn is_file(p: impl AsRef<std::path::Path>) -> bool {
    p.as_ref().is_file()
}

#[cfg(target_arch = "wasm32")]
pub use web::*;

#[cfg(target_arch = "wasm32")]
mod web {
    use std::collections::{BTreeMap, BTreeSet};
    use std::io::{Error, ErrorKind, Result};
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::time::SystemTime;

    const PREFIX: &str = "potluck:fs:";

    struct Store {
        files: BTreeMap<String, Vec<u8>>,
        dirs: BTreeSet<String>,
        loaded: bool,
    }
    static STORE: Mutex<Store> = Mutex::new(Store { files: BTreeMap::new(), dirs: BTreeSet::new(), loaded: false });

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    fn key(p: &Path) -> String {
        let s = p.to_string_lossy().replace('\\', "/");
        let mut out = Vec::new();
        for part in s.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    out.pop();
                }
                x => out.push(x),
            }
        }
        out.join("/")
    }

    fn b64(data: &[u8]) -> String {
        const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
        for c in data.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            s.push(A[(n >> 18) as usize & 63] as char);
            s.push(A[(n >> 12) as usize & 63] as char);
            s.push(if c.len() > 1 { A[(n >> 6) as usize & 63] as char } else { '=' });
            s.push(if c.len() > 2 { A[n as usize & 63] as char } else { '=' });
        }
        s
    }

    fn unb64(s: &str) -> Vec<u8> {
        let v = |c: u8| match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => 255,
        };
        let mut out = Vec::with_capacity(s.len() / 4 * 3);
        for c in s.as_bytes().chunks(4) {
            let d: Vec<u8> = c.iter().map(|&b| v(b)).filter(|&x| x != 255).collect();
            if d.len() < 2 {
                break;
            }
            let n = d.iter().enumerate().fold(0u32, |n, (i, &x)| n | (x as u32) << (18 - 6 * i));
            out.push((n >> 16) as u8);
            if d.len() > 2 {
                out.push((n >> 8) as u8);
            }
            if d.len() > 3 {
                out.push(n as u8);
            }
        }
        out
    }

    fn load(st: &mut Store) {
        if st.loaded {
            return;
        }
        st.loaded = true;
        let Some(ls) = storage() else { return };
        for i in 0..ls.length().unwrap_or(0) {
            let Ok(Some(k)) = ls.key(i) else { continue };
            let Some(path) = k.strip_prefix(PREFIX) else { continue };
            if let Some(d) = path.strip_prefix("dir:") {
                st.dirs.insert(d.to_string());
            } else if let Some(f) = path.strip_prefix("file:") {
                if let Ok(Some(v)) = ls.get_item(&k) {
                    st.files.insert(f.to_string(), unb64(&v));
                }
            }
        }
    }

    fn put(kind: &str, k: &str, v: &str) -> Result<()> {
        let ls = storage().ok_or_else(|| Error::new(ErrorKind::Unsupported, "this browser keeps nothing for the page"))?;
        ls.set_item(&format!("{PREFIX}{kind}:{k}"), v).map_err(|_| Error::other("the browser's storage is full"))
    }

    fn unput(kind: &str, k: &str) {
        if let Some(ls) = storage() {
            let _ = ls.remove_item(&format!("{PREFIX}{kind}:{k}"));
        }
    }

    fn parents(k: &str) -> impl Iterator<Item = String> + '_ {
        k.match_indices('/').map(|(i, _)| k[..i].to_string())
    }

    pub fn write(p: impl AsRef<Path>, data: impl AsRef<[u8]>) -> Result<()> {
        let k = key(p.as_ref());
        let data = data.as_ref();
        let mut st = STORE.lock().unwrap();
        load(&mut st);
        put("file", &k, &b64(data))?;
        for d in parents(&k) {
            if st.dirs.insert(d.clone()) {
                let _ = put("dir", &d, "1");
            }
        }
        st.files.insert(k, data.to_vec());
        Ok(())
    }

    pub fn read(p: impl AsRef<Path>) -> Result<Vec<u8>> {
        let k = key(p.as_ref());
        let mut st = STORE.lock().unwrap();
        load(&mut st);
        st.files.get(&k).cloned().ok_or_else(|| Error::new(ErrorKind::NotFound, "no such file"))
    }

    pub fn read_to_string(p: impl AsRef<Path>) -> Result<String> {
        String::from_utf8(read(p)?).map_err(|_| Error::new(ErrorKind::InvalidData, "not text"))
    }

    pub fn create_dir_all(p: impl AsRef<Path>) -> Result<()> {
        let k = key(p.as_ref());
        let mut st = STORE.lock().unwrap();
        load(&mut st);
        for d in parents(&k).chain(std::iter::once(k.clone())).filter(|d| !d.is_empty()) {
            if st.dirs.insert(d.clone()) {
                let _ = put("dir", &d, "1");
            }
        }
        Ok(())
    }

    pub fn remove_file(p: impl AsRef<Path>) -> Result<()> {
        let k = key(p.as_ref());
        let mut st = STORE.lock().unwrap();
        load(&mut st);
        if st.files.remove(&k).is_none() {
            return Err(Error::new(ErrorKind::NotFound, "no such file"));
        }
        unput("file", &k);
        Ok(())
    }

    pub fn remove_dir_all(p: impl AsRef<Path>) -> Result<()> {
        let k = key(p.as_ref());
        let under = format!("{k}/");
        let mut st = STORE.lock().unwrap();
        load(&mut st);
        let files: Vec<String> = st.files.keys().filter(|f| **f == k || f.starts_with(&under)).cloned().collect();
        let dirs: Vec<String> = st.dirs.iter().filter(|d| **d == k || d.starts_with(&under)).cloned().collect();
        if files.is_empty() && dirs.is_empty() {
            return Err(Error::new(ErrorKind::NotFound, "no such folder"));
        }
        for f in files {
            st.files.remove(&f);
            unput("file", &f);
        }
        for d in dirs {
            st.dirs.remove(&d);
            unput("dir", &d);
        }
        Ok(())
    }

    pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<()> {
        let (a, b) = (key(from.as_ref()), key(to.as_ref()));
        let under = format!("{a}/");
        let moved: Vec<(String, Vec<u8>)> = {
            let mut st = STORE.lock().unwrap();
            load(&mut st);
            st.files.iter().filter(|(f, _)| **f == a || f.starts_with(&under)).map(|(f, v)| (f.clone(), v.clone())).collect()
        };
        if moved.is_empty() {
            return Err(Error::new(ErrorKind::NotFound, "no such file"));
        }
        for (f, v) in &moved {
            write(format!("{b}{}", &f[a.len()..]), v)?;
        }
        for (f, _) in moved {
            let _ = remove_file(&f);
        }
        Ok(())
    }

    pub fn exists(p: impl AsRef<Path>) -> bool {
        is_file(p.as_ref()) || is_dir(p.as_ref())
    }

    pub fn is_file(p: impl AsRef<Path>) -> bool {
        let k = key(p.as_ref());
        let mut st = STORE.lock().unwrap();
        load(&mut st);
        st.files.contains_key(&k)
    }

    pub fn is_dir(p: impl AsRef<Path>) -> bool {
        let k = key(p.as_ref());
        let mut st = STORE.lock().unwrap();
        load(&mut st);
        st.dirs.contains(&k)
    }

    pub fn canonicalize(p: impl AsRef<Path>) -> Result<PathBuf> {
        Ok(PathBuf::from(key(p.as_ref())))
    }

    /// What `metadata` says of a file kept in the page.
    pub struct Metadata {
        len: u64,
        dir: bool,
    }
    impl Metadata {
        pub fn len(&self) -> u64 {
            self.len
        }
        pub fn is_empty(&self) -> bool {
            self.len == 0
        }
        pub fn is_dir(&self) -> bool {
            self.dir
        }
        pub fn is_file(&self) -> bool {
            !self.dir
        }
        /// Nothing records when a file changed in the page.
        pub fn modified(&self) -> Result<SystemTime> {
            Ok(SystemTime::UNIX_EPOCH)
        }
    }

    pub fn metadata(p: impl AsRef<Path>) -> Result<Metadata> {
        let k = key(p.as_ref());
        let mut st = STORE.lock().unwrap();
        load(&mut st);
        if let Some(f) = st.files.get(&k) {
            Ok(Metadata { len: f.len() as u64, dir: false })
        } else if st.dirs.contains(&k) {
            Ok(Metadata { len: 0, dir: true })
        } else {
            Err(Error::new(ErrorKind::NotFound, "no such file"))
        }
    }

    pub struct DirEntry {
        path: PathBuf,
        meta: Metadata,
    }
    impl DirEntry {
        pub fn path(&self) -> PathBuf {
            self.path.clone()
        }
        pub fn file_name(&self) -> std::ffi::OsString {
            self.path.file_name().map(|n| n.to_os_string()).unwrap_or_default()
        }
        pub fn metadata(&self) -> Result<Metadata> {
            Ok(Metadata { len: self.meta.len, dir: self.meta.dir })
        }
    }

    pub struct ReadDir(std::vec::IntoIter<Result<DirEntry>>);
    impl Iterator for ReadDir {
        type Item = Result<DirEntry>;
        fn next(&mut self) -> Option<Self::Item> {
            self.0.next()
        }
    }

    pub fn read_dir(p: impl AsRef<Path>) -> Result<ReadDir> {
        let given = p.as_ref();
        let k = key(given);
        let under = if k.is_empty() { String::new() } else { format!("{k}/") };
        let mut st = STORE.lock().unwrap();
        load(&mut st);
        if !k.is_empty() && !st.dirs.contains(&k) {
            return Err(Error::new(ErrorKind::NotFound, "no such folder"));
        }
        let mut seen: BTreeMap<String, Metadata> = BTreeMap::new();
        for (f, v) in st.files.range(under.clone()..) {
            let Some(rest) = f.strip_prefix(&under) else { break };
            match rest.split_once('/') {
                None => {
                    seen.insert(rest.to_string(), Metadata { len: v.len() as u64, dir: false });
                }
                Some((d, _)) => {
                    seen.entry(d.to_string()).or_insert(Metadata { len: 0, dir: true });
                }
            }
        }
        for d in st.dirs.range(under.clone()..) {
            let Some(rest) = d.strip_prefix(&under) else { break };
            let name = rest.split('/').next().unwrap_or(rest);
            if !name.is_empty() {
                seen.entry(name.to_string()).or_insert(Metadata { len: 0, dir: true });
            }
        }
        let items: Vec<_> = seen.into_iter().map(|(n, meta)| Ok(DirEntry { path: given.join(n), meta })).collect();
        Ok(ReadDir(items.into_iter()))
    }
}
