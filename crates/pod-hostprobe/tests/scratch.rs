//! `Settings::scratch`: the rows that make a node or a file make it in a
//! private directory of the base of the caller, two runs at once do not
//! collide, nothing stays, and a stale directory of an earlier probe is named
//! and no new node is made. A probe child of this binary runs each row: no
//! libtest.

#[cfg(target_os = "linux")]
fn main() {
    use pod_hostprobe::child::Spawner;
    use pod_hostprobe::verdict::Verdict;
    use pod_hostprobe::{Settings, run_child};

    const ROWS: [&str; 6] = [
        "mknod(chr 1:3 /tmp/nodprobe)",
        "mknod(chr 0:0 = whiteout)",
        "mknod(chr 4:1 /tmp/ttyprobe)",
        "chown(f,0,0)",
        "lchown(f,0,42)",
        "exec(/tmp/execprobe)",
    ];

    let settings = Settings::default();
    let args: Vec<String> = std::env::args().collect();
    if args.get(1) == Some(&settings.child_flag) {
        let name = args.get(2).map_or("", String::as_str);
        std::process::exit(run_child(name, &mut std::io::stdout()));
    }

    let base = pod_core::files::new_temp_dir(&std::env::temp_dir(), "hostprobe-scratch").expect("a base dir");
    let with = Settings::default().with_scratch(&base);
    for row in ROWS {
        assert!(pod_hostprobe::probes::find(row).is_some(), "no row {row}");
    }

    // Four censuses at once in one base: no collision, and nothing stays.
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                let spawner = Spawner::new(&with);
                for row in ROWS {
                    let o = spawner.run_probe(row, 0);
                    assert!(!o.reason.contains("stays"), "{row}: {}", o.reason);
                    assert!(!o.reason.contains("already exists"), "{row}: {}", o.reason);
                }
            });
        }
    });
    let left: Vec<_> = std::fs::read_dir(&base).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert!(left.is_empty(), "the base holds {left:?}");

    // A stale directory of this user: the row names it and makes no node.
    let stale = base.join("pod-hostprobe-stale-0123456789abcdef");
    std::fs::create_dir(&stale).unwrap();
    std::fs::write(stale.join("nodprobe-0123456789abcdef"), b"").unwrap();
    let spawner = Spawner::new(&with);
    for row in ROWS {
        let o = spawner.run_probe(row, 0);
        assert_eq!(o.verdict, Verdict::Skip, "{row}: {}", o.reason);
        assert!(o.reason.contains(&stale.display().to_string()), "{row}: {}", o.reason);
    }
    let left: Vec<_> = std::fs::read_dir(&base).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left.len(), 1, "a probe made a node next to the stale one: {left:?}");

    // A base that is not a path: a skip, no fall back to /tmp.
    let bad = Settings::default().with_scratch("relative/dir");
    let o = Spawner::new(&bad).run_probe(ROWS[0], 0);
    assert_eq!(o.verdict, Verdict::Skip, "{}", o.reason);
    assert!(o.reason.contains("Settings::scratch"), "{}", o.reason);

    let _ = std::fs::remove_dir_all(&base);
    println!("scratch: a private directory, no collision, a stale node named");
}

#[cfg(not(target_os = "linux"))]
fn main() {
    println!("scratch: skipping, pod-hostprobe is Linux only");
}
