//! Locate the collection inside Arena's memory.
//!
//! The collection is a table of (card id, copies). Cards that appear in the
//! player's own decks are used to recognise it, so nothing has to be typed.
pub mod memory;

use memchr::memmem;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

/// Written by root at install: who may use the installed reader. A fixed path,
/// because the program can be started through any link to it.
pub const UID_FILE: &str = "/Library/PrivilegedHelperTools/io.github.gasparegas.wildledger-scan.uid";
const STRIDES: [usize; 3] = [4, 3, 2]; // 32-bit words from one entry to the next
const MIN_SIZE: usize = 200;
const MAX_REGION: u64 = 256 * 1024 * 1024;
const MARGIN: usize = 256 * 1024;
const MAX_INPUT: u64 = 5 * 1024 * 1024;

pub trait Memory {
    /// (address, size) of every readable and writable region.
    fn regions(&self) -> Vec<(u64, u64)>;
    /// Empty when the memory cannot be read.
    fn read(&self, address: u64, length: u64) -> Vec<u8>;
    /// False once the game has quit: whatever was read is then incomplete.
    fn alive(&self) -> bool {
        true
    }
}

pub struct Request {
    pub known: HashSet<u32>,
    pub search: Vec<u32>,
    /// Card id -> (most copies in one deck, number of decks).
    pub refs: HashMap<u32, (i64, i64)>,
}

pub struct Found {
    /// In the order the table lists them.
    pub counts: indexmap_lite::Counts,
    pub matched: usize,
    pub total: usize,
}

/// Just enough of an ordered map: the first quantity seen for a card wins.
pub mod indexmap_lite {
    use std::collections::HashMap;

    #[derive(Default, Clone)]
    pub struct Counts {
        order: Vec<u32>,
        values: HashMap<u32, i64>,
    }

    impl Counts {
        pub fn add(&mut self, id: u32, qty: i64) {
            if let std::collections::hash_map::Entry::Vacant(slot) = self.values.entry(id) {
                slot.insert(qty);
                self.order.push(id);
            }
        }
        pub fn len(&self) -> usize {
            self.order.len()
        }
        pub fn is_empty(&self) -> bool {
            self.order.is_empty()
        }
        pub fn get(&self, id: u32) -> i64 {
            self.values.get(&id).copied().unwrap_or(0)
        }
        pub fn iter(&self) -> impl Iterator<Item = (u32, i64)> + '_ {
            self.order.iter().map(|id| (*id, self.values[id]))
        }
        pub fn clear(&mut self) {
            self.order.clear();
            self.values.clear();
        }
    }

    impl std::ops::Index<&u32> for Counts {
        type Output = i64;
        fn index(&self, id: &u32) -> &i64 {
            &self.values[id]
        }
    }
}
use indexmap_lite::Counts;

/// Group neighbouring hits: (distinct cards, start, end), densest first.
fn clusters(mut hits: Vec<(usize, u32)>) -> Vec<(usize, usize, usize)> {
    hits.sort_unstable();
    let mut groups: Vec<(HashSet<u32>, usize, usize)> = Vec::new();
    for (address, id) in hits {
        match groups.last_mut() {
            Some(group) if address - group.2 <= 16 * 1024 => {
                group.0.insert(id);
                group.2 = address;
            }
            _ => groups.push((HashSet::from([id]), address, address)),
        }
    }
    let mut out: Vec<_> = groups.into_iter().map(|(ids, a, b)| (ids.len(), a, b)).collect();
    out.sort_unstable_by(|a, b| b.cmp(a));
    out
}

/// Every run of (known card id, 1..400) pairs in a block of memory.
fn tables(data: &[u8], known: &HashSet<u32>, mut found: impl FnMut(&Counts)) {
    const MAX_GAP: usize = 64;
    let words: Vec<u32> = data.chunks_exact(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect();
    for stride in STRIDES {
        for offset in 0..stride {
            let (mut run, mut misses) = (Counts::default(), 0);
            for i in (offset..words.len().saturating_sub(1)).step_by(stride) {
                let (id, qty) = (words[i], words[i + 1]);
                if qty > 0 && qty <= 400 && known.contains(&id) {
                    run.add(id, i64::from(qty));
                    misses = 0;
                    continue;
                }
                misses += 1;
                if misses > MAX_GAP && !run.is_empty() {
                    if run.len() >= MIN_SIZE {
                        found(&run);
                    }
                    run.clear();
                }
            }
            if run.len() >= MIN_SIZE {
                found(&run);
            }
        }
    }
}

pub fn find_collection(memory: &dyn Memory, request: &Request) -> Option<Found> {
    search(memory, request, &mut |_| {})
}

/// Append one percentage to a file the app made. This may run as root: nothing
/// is created, no link is followed and only an ordinary user's file is written.
pub fn report(file: &Path, percent: u8) {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.append(true);
    #[cfg(target_os = "macos")]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, 0x100 | 0x4); // O_NOFOLLOW | O_NONBLOCK
    #[cfg(all(unix, not(target_os = "macos")))]
    if std::fs::symlink_metadata(file).is_ok_and(|m| m.is_symlink()) {
        return;
    }
    let Ok(mut handle) = options.open(file) else { return };
    let Ok(info) = handle.metadata() else { return };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if info.uid() == 0 || info.nlink() != 1 {
            return;
        }
    }
    if info.is_file() {
        let _ = writeln!(handle, "{percent}");
    }
}

fn search(memory: &dyn Memory, request: &Request, progress: &mut dyn FnMut(u8)) -> Option<Found> {
    let refs = &request.refs;
    let needles: Vec<(u32, [u8; 8])> = request.search.iter().map(|&id| {
        let mut needle = [0; 8];
        needle[..4].copy_from_slice(&id.to_le_bytes());
        needle[4..].copy_from_slice(&4u32.to_le_bytes());
        (id, needle)
    }).collect();
    let finders: Vec<_> = needles.iter().map(|(id, n)| (*id, memmem::Finder::new(n))).collect();
    let mut best = Counts::default();
    let mut rank = (0usize, 0usize, 0i64);
    let regions: Vec<_> = memory.regions().into_iter().filter(|(_, size)| *size <= MAX_REGION).collect();
    let total = regions.iter().map(|(_, size)| size).sum::<u64>().max(1);
    let (mut done, mut shown) = (0u64, 0u8);
    for (base, size) in regions {
        let percent = (done * 100 / total) as u8;
        if percent > shown {
            shown = percent;
            progress(percent);
        }
        done += size;
        let data = memory.read(base, size);
        if finders.iter().filter(|(_, f)| f.find(&data).is_some()).count() < 3 {
            continue;
        }
        let mut hits = Vec::new();
        for (id, finder) in &finders {
            let mut from = 0;
            while let Some(at) = finder.find(&data[from..]) {
                hits.push((from + at, *id));
                from += at + 1;
            }
        }
        for (distinct, start, end) in clusters(hits).into_iter().take(5) {
            if distinct < 3 {
                break;
            }
            let window = &data[start.saturating_sub(MARGIN) & !3..(end + MARGIN).min(data.len())];
            tables(window, &request.known, |table| {
                // Arena keeps at most four copies of nearly every card.
                let over = table.iter().filter(|(_, q)| *q > 4).count();
                if over as f64 > 0.02 * table.len() as f64 {
                    return;
                }
                let coverage = refs.iter().filter(|(id, (most, _))| table.get(**id) >= *most).count();
                // Fewest impossible counts wins a tie: a wrong stride reads the
                // table's internal links as quantities.
                let candidate = (coverage, table.len(), -(over as i64));
                if candidate > rank {
                    best = table.clone();
                    rank = candidate;
                }
            });
        }
        // A list of just the deck cards also matches; the collection is far bigger.
        if rank.0 as f64 >= 0.8 * refs.len() as f64 && best.len() >= 2 * refs.len() {
            break;
        }
    }
    progress(100);
    if (rank.0 as f64) < (0.3 * refs.len() as f64).max(3.0) {
        return None;
    }
    Some(Found { counts: best, matched: rank.0, total: refs.len() })
}

fn numbers(value: &Value) -> Option<Vec<u32>> {
    value.as_array()?.iter().map(|n| u32::try_from(n.as_u64()?).ok()).collect()
}

#[derive(Debug, PartialEq)]
pub enum Caller {
    /// Started normally, or already as administrator.
    Plain,
    /// The installed reader, started by the person who installed it.
    Installed,
    Refused,
}

/// `allowed` is the content of the file written when the reader was installed.
pub fn caller(real: u32, effective: u32, allowed: Option<&str>) -> Caller {
    if real == 0 || effective != 0 {
        Caller::Plain
    } else if allowed.and_then(|t| t.trim().parse().ok()) == Some(real) {
        Caller::Installed
    } else {
        Caller::Refused
    }
}

fn parse(source: impl Read) -> Option<Request> {
    let mut text = String::new();
    source.take(MAX_INPUT + 1).read_to_string(&mut text).ok()?;
    if text.len() as u64 > MAX_INPUT {
        return None;
    }
    let value: Value = serde_json::from_str(&text).ok()?;
    let refs = value["refs"].as_object()?.iter()
        .map(|(id, pair)| Some((id.parse().ok()?, (pair[0].as_i64()?, pair[1].as_i64()?))))
        .collect::<Option<HashMap<_, _>>>()?;
    let search = numbers(&value["search"])?;
    (search.len() >= 3 && search.len() <= 16)
        .then(|| Some(Request { known: numbers(&value["known"])?.into_iter().collect(), search, refs }))?
}

fn read_request(path: &Path) -> Option<Request> {
    // This may run with raised rights: take only a small ordinary file.
    let info = std::fs::metadata(path).ok()?;
    if !info.is_file() || info.len() > MAX_INPUT {
        return None;
    }
    parse(std::fs::File::open(path).ok()?)
}

/// The whole job of the program: one JSON answer.
pub fn run(input: &Path, open: impl FnOnce() -> Result<Box<dyn Memory>, &'static str>) -> Value {
    let file = input.with_file_name("progress");
    answer(read_request(input), open, &mut |percent| report(&file, percent))
}

/// The installed reader takes its request on standard input, never as a path.
pub fn run_piped(input: impl Read, open: impl FnOnce() -> Result<Box<dyn Memory>, &'static str>,
                 progress: &mut dyn FnMut(u8)) -> Value {
    // The game is opened and checked before anything the caller sent is read.
    match open() {
        Ok(memory) => answer(parse(input), || Ok(memory), progress),
        Err(code) => json!({"ok": false, "error": code}),
    }
}

fn answer(request: Option<Request>, open: impl FnOnce() -> Result<Box<dyn Memory>, &'static str>,
          progress: &mut dyn FnMut(u8)) -> Value {
    let failed = |code: &str| json!({"ok": false, "error": code});
    let Some(request) = request else { return failed("bad_input") };
    let memory = match open() {
        Ok(memory) => memory,
        Err(code) => return failed(code),
    };
    // A real game always has memory to list: seeing none means being refused.
    if memory.regions().is_empty() {
        return failed("no_access");
    }
    let found = search(memory.as_ref(), &request, progress);
    if !memory.alive() {
        return failed("arena_not_running");
    }
    match found {
        None => failed("not_found"),
        Some(found) => {
            let counts: Map<String, Value> = found.counts.iter().map(|(i, q)| (i.to_string(), q.into())).collect();
            json!({"ok": true, "counts": counts, "matched": found.matched, "total": found.total})
        }
    }
}
