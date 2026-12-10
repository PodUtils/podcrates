use std::path::PathBuf;

use pod_core::Event;
use pod_relay_serve::ssh::keys::List;

use super::*;

fn dir(tag: &str) -> PathBuf {
    let mut random = [0u8; 8];
    OsEntropy.fill(&mut random).unwrap();
    let dir = std::env::temp_dir().join(format!("podrelay-kept-{tag}-{:016x}", u64::from_le_bytes(random)));
    pod_core::files::private_dir(&dir).unwrap();
    dir
}

fn quiet() -> Arc<dyn Events> {
    Arc::new(|_: Event| {})
}

fn kept() -> Kept {
    Kept { pairs: None, quota: None, usage: None, publish: Vec::new() }
}

/// A pair made by one run is in the file, of mode 0600, and the next run
/// that names the file holds it; the words say the count.
#[test]
fn the_pairs_of_a_file_outlive_a_restart() {
    let dir = dir("pairs");
    let file = dir.join("pairs.json");
    let (first, words) = pairs(&file).unwrap();
    assert!(words.ends_with("pairs.json (0 now)"), "{words}");
    let made = first.make(now_ms()).expect("a pair");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains(&made.name) && !text.contains(&made.connect), "the name, and never a token: {text}");
    drop(first);
    let (again, words) = pairs(&file).unwrap();
    assert_eq!(again.len(), 1, "the pair of the run before");
    assert!(words.ends_with("pairs.json (1 now)"), "{words}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file in a directory that is not there, under a file, or that is a
/// directory itself is refused (78) with its flag and its path; nothing is
/// left in a directory that takes it.
#[test]
fn a_file_whose_directory_cannot_take_it_is_refused() {
    let dir = dir("writable");
    let plain = dir.join("plain");
    std::fs::write(&plain, "x").unwrap();
    let rows = [
        (dir.join("gone").join("p.json"), "gone"),
        (plain.join("p.json"), "is not a directory"),
        (dir.clone(), "a directory, where the daemon keeps one file"),
    ];
    for (path, says) in &rows {
        let refused = pairs(path).err().unwrap_or_else(|| panic!("{} taken", path.display()));
        assert_eq!(refused.class, Class::Config, "{refused}");
        let text = refused.to_string();
        assert!(text.contains(&format!("--pairs {}: ", path.display())) && text.contains(says), "{text}");
    }
    assert!(writable("usage", &dir.join("counts.json")).is_ok());
    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(Result::ok).map(|e| e.file_name()).collect();
    assert_eq!(left, [std::ffi::OsString::from("plain")], "the probe is gone");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A quota or a file of counts counts the keys that mint: a road that mints
/// for anyone or for nobody refuses it (64); a road that mints for keys
/// keeps the counts in the file, and the words say the quota.
#[test]
fn the_counts_go_with_a_mint_for_keys() {
    let none = counts(&kept(), &Mint::Anyone, &quiet()).unwrap();
    assert_eq!((none.0.quota(), none.1.as_str()), (None, ""), "nothing asked, nothing said");
    for (mint, word) in [(Mint::Anyone, "anyone"), (Mint::Nobody, "nobody")] {
        let quota = Kept { quota: Some(10), ..kept() };
        let refused = counts(&quota, &mint, &quiet()).err().unwrap_or_else(|| panic!("a quota for {word}"));
        assert!(refused.class == Class::Usage && refused.to_string().contains("--quota counts the keys"), "{refused}");
        let file = Kept { usage: Some("counts.json".into()), ..kept() };
        let refused = counts(&file, &mint, &quiet()).err().unwrap_or_else(|| panic!("counts for {word}"));
        assert!(refused.to_string().contains("--usage counts the keys that mint"), "{refused}");
    }
    let dir = dir("counts");
    let file = dir.join("counts.json");
    let mint = Mint::Keys(List::File(dir.join("keys")));
    let asked = Kept { quota: Some(1024), usage: Some(file.clone()), ..kept() };
    let (usage, words) = counts(&asked, &mint, &quiet()).unwrap();
    assert_eq!(usage.quota(), Some(1 << 30));
    assert!(words.starts_with(", a quota of ") && words.ends_with("counts.json (0 keys now)"), "{words}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn each_published_name_goes_to_its_pair_and_a_name_of_the_host_is_refused() {
    let rows = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let names = rows(&["mw-1.ssh.example"]);
    let pair = "p-0123456789abcdef0123456789abcdef";
    let (table, words) = published(&rows(&[&format!("Site.Example.Org={pair}")]), &names).unwrap();
    assert_eq!(table.len(), 1);
    assert!(words.contains(&format!("site.example.org to the node of {pair}")), "{words}");
    assert_eq!(published(&[], &names).unwrap().1, "", "no name, no words");
    let Err(own) = published(&rows(&[&format!("MW-1.ssh.example={pair}")]), &names) else {
        panic!("the host's own name was published");
    };
    assert!(own.class == Class::Usage && own.to_string().contains("this host's own"), "{own}");
    for wrong in [vec!["site.example.org".to_string()], rows(&[&format!("*.example.org={pair}")])] {
        let refused = published(&wrong, &names).err().unwrap_or_else(|| panic!("{wrong:?} published"));
        assert!(refused.class == Class::Usage && refused.to_string().contains("--publish "), "{refused}");
    }
}

#[test]
fn the_words_of_the_flags_give_each_flag_again() {
    let asked = Kept {
        pairs: Some("/var/lib/podrelay/pairs.json".into()),
        quota: Some(512),
        usage: Some("/srv/counts.json".into()),
        publish: vec!["site.example.org=p-1".into()],
    };
    let mut words = Vec::new();
    asked.words(&mut words);
    assert_eq!(
        words,
        [
            "--pairs",
            "/var/lib/podrelay/pairs.json",
            "--usage",
            "/srv/counts.json",
            "--quota",
            "512",
            "--publish",
            "site.example.org=p-1"
        ]
    );
    assert_eq!(asked.dirs(), [Path::new("/var/lib/podrelay"), Path::new("/srv")]);
    assert_eq!(asked.given(), Some("pairs"));
    assert_eq!(kept().given(), None);
}
