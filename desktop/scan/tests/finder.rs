//! A fake Arena: memory is a list of blocks holding an invented collection.
use std::collections::HashSet;
use wildledger_scan::{find_collection, run, Memory, Request};

struct Fake(Vec<(u64, Vec<u8>)>);

impl Memory for Fake {
    fn regions(&self) -> Vec<(u64, u64)> {
        self.0.iter().map(|(at, data)| (*at, data.len() as u64)).collect()
    }
    fn read(&self, at: u64, _len: u64) -> Vec<u8> {
        self.0.iter().find(|r| r.0 == at).map(|r| r.1.clone()).unwrap_or_default()
    }
}

fn words(pairs: impl Iterator<Item = (u32, u32)>, stride: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for (id, qty) in pairs {
        let mut entry = vec![0u32; stride];
        entry[0] = id;
        entry[1] = qty;
        out.extend(entry.iter().flat_map(|w| w.to_le_bytes()));
    }
    out
}

fn request() -> Request {
    Request {
        known: (1000..2000).collect::<HashSet<u32>>(),
        search: (1000..1010).collect(),
        refs: (1000..1040).map(|id| (id, (4, 1))).collect(),
    }
}

fn owned() -> impl Iterator<Item = (u32, u32)> {
    (1000..1400).map(|id| (id, if id < 1040 { 4 } else { id % 3 + 1 }))
}

#[test]
fn finds_the_collection_among_other_data() {
    for stride in [2, 3, 4] {
        let deck_only = words((1000..1040).map(|id| (id, 4)), 2);
        let mut table = vec![7u8; 4096];
        table.extend(words(owned(), stride));
        let fake = Fake(vec![(0x1000, deck_only), (0x900000, vec![0; 1024]), (0x2000000, table)]);
        let found = find_collection(&fake, &request()).unwrap();
        assert_eq!(found.matched, 40);
        assert_eq!(found.counts.len(), 400, "stride {stride}");
        assert!(owned().all(|(id, qty)| found.counts[&id] == i64::from(qty)));
    }
}

#[test]
fn a_game_that_closes_mid_scan_finds_nothing() {
    struct Gone;
    impl Memory for Gone {
        fn regions(&self) -> Vec<(u64, u64)> {
            vec![(0x1000, 4096), (0x9000, 1 << 40)]
        }
        fn read(&self, _: u64, _: u64) -> Vec<u8> {
            Vec::new()
        }
    }
    assert!(find_collection(&Gone, &request()).is_none());
}

#[test]
fn input_that_is_not_a_request_is_refused() {
    let dir = std::env::temp_dir().join(format!("wl-scan-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("in.json");
    for bad in ["not json".to_string(), "{}".to_string(), " ".repeat(6 * 1024 * 1024)] {
        std::fs::write(&file, bad).unwrap();
        assert_eq!(run(&file, || unreachable!())["error"], "bad_input");
    }
    assert_eq!(run(&dir, || unreachable!())["error"], "bad_input");
}

/// Arena quits after the first block was read: what was seen is only part of it.
#[test]
fn a_game_that_dies_halfway_gives_no_collection() {
    struct Dying(Fake);
    impl Memory for Dying {
        fn regions(&self) -> Vec<(u64, u64)> {
            self.0.regions()
        }
        fn read(&self, at: u64, len: u64) -> Vec<u8> {
            if at == 0x1000 { self.0.read(at, len) } else { Vec::new() }
        }
        fn alive(&self) -> bool {
            false
        }
    }
    let dir = std::env::temp_dir().join(format!("wl-dying-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("in.json");
    let known: Vec<u32> = (1000..2000).collect();
    let refs: serde_json::Map<_, _> = (1000..1040).map(|i| (i.to_string(), serde_json::json!([4, 1]))).collect();
    let search: Vec<u32> = (1000..1010).collect();
    std::fs::write(&input, serde_json::json!({"known": known, "search": search, "refs": refs}).to_string()).unwrap();
    let decks = words((1000..1220).map(|id| (id, 4)), 2);
    let fake = Fake(vec![(0x1000, decks), (0x2000000, words(owned(), 2))]);
    let answer = run(&input, || Ok(Box::new(Dying(fake))));
    assert_eq!(answer, serde_json::json!({"ok": false, "error": "arena_not_running"}));
}

/// Installed with rights, the reader serves one person and takes no file path.
#[test]
fn the_installed_reader_only_serves_who_installed_it() {
    use wildledger_scan::{caller, Caller};
    assert_eq!(caller(501, 501, None), Caller::Plain);
    assert_eq!(caller(0, 0, None), Caller::Plain); // sudo or the password window
    assert_eq!(caller(501, 0, Some("501\n")), Caller::Installed);
    for other in [Some("502"), Some(""), Some("x"), None] {
        assert_eq!(caller(501, 0, other), Caller::Refused);
    }
}

#[test]
fn the_installed_reader_opens_the_game_before_reading_the_request() {
    struct Untouched;
    impl std::io::Read for Untouched {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            panic!("read while still privileged");
        }
    }
    let answer = wildledger_scan::run_piped(Untouched, || Err("arena_not_running"), &mut |_| {});
    assert_eq!(answer["error"], "arena_not_running");
}

#[cfg(target_os = "macos")]
#[test]
fn another_users_process_is_not_accepted() {
    use wildledger_scan::memory::{program_name, same_user};
    let mine = std::process::id() as i32;
    let me = String::from_utf8(std::process::Command::new("/usr/bin/id").arg("-u").output().unwrap().stdout).unwrap();
    let me: u32 = me.trim().parse().unwrap();
    assert!(same_user(mine, me));
    assert!(!same_user(mine, me + 1));
    assert!(!same_user(1, me), "launchd belongs to root");
    assert!(program_name(mine).unwrap().starts_with("finder"));
}

#[test]
fn progress_only_moves_forward_and_stays_within_bounds() {
    struct Blank;
    impl wildledger_scan::Memory for Blank {
        fn regions(&self) -> Vec<(u64, u64)> { (0..400).map(|n| (n * 4096, 4096)).collect() }
        fn read(&self, _: u64, length: u64) -> Vec<u8> { vec![0; length as usize] }
    }
    let input = br#"{"known":[1,2,3],"search":[1,2,3],"refs":{}}"#;
    let mut seen = Vec::new();
    wildledger_scan::run_piped(&input[..], || Ok(Box::new(Blank)), &mut |p| seen.push(p));
    assert_eq!(seen.last(), Some(&100));
    assert!(seen.windows(2).all(|w| w[0] < w[1]), "{seen:?}");
}

#[cfg(unix)]
#[test]
fn progress_is_written_only_to_an_ordinary_file_that_is_already_there() {
    let dir = std::env::temp_dir().join(format!("wl-progress-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (file, link, target) = (dir.join("progress"), dir.join("link"), dir.join("target"));
    wildledger_scan::report(&file, 5);
    assert!(!file.exists(), "never created");
    std::fs::write(&file, "").unwrap();
    wildledger_scan::report(&file, 5);
    wildledger_scan::report(&file, 6);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "5\n6\n");
    std::fs::write(&target, "keep").unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();
    wildledger_scan::report(&link, 7);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep", "links are not followed");
}

#[test]
fn seeing_no_memory_at_all_is_a_refusal_not_an_empty_collection() {
    struct Nothing;
    impl wildledger_scan::Memory for Nothing {
        fn regions(&self) -> Vec<(u64, u64)> { Vec::new() }
        fn read(&self, _: u64, _: u64) -> Vec<u8> { Vec::new() }
    }
    let input = br#"{"known":[1,2,3],"search":[1,2,3],"refs":{}}"#;
    let answer = wildledger_scan::run_piped(&input[..], || Ok(Box::new(Nothing)), &mut |_| {});
    assert_eq!(answer["error"], "no_access");
}
