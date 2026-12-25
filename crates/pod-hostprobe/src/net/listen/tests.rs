use std::net::{IpAddr, TcpListener};
use std::path::{Path, PathBuf};

use super::host::{Reason, listening, listening_at, owners};
use super::*;

const V4_HEAD: &str =
    "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n";
const V6_HEAD: &str = "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n";

/// A file of a Linux host with sshd, a resolver stub, a local database, one
/// connection, and one socket that is not listening.
fn real_v4() -> String {
    format!(
        "{V4_HEAD}\
   0: 00000000:0016 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 18221 1 ffff8a2e0f1b8000 100 0 0 10 0\n\
   1: 3500007F:0035 00000000:0000 0A 00000000:00000000 00:00000000 00000000   101        0 15972 1 ffff8a2e0f1ba000 100 0 0 10 0\n\
   2: 0100007F:1538 00000000:0000 0A 00000000:00000000 00:00000000 00000000   110        0 20417 1 ffff8a2e0f1bc000 100 0 0 10 0\n\
   3: 0F02000A:0016 0602000A:C2F4 01 00000000:00000000 02:000A3C2E 00000000     0        0 44018 2 ffff8a2e0f1be000 20 4 29 10 -1\n"
    )
}

fn real_v6() -> String {
    format!(
        "{V6_HEAD}\
   0: 00000000000000000000000000000000:0016 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 18235 1 ffff8a2e0f1c0000 100 0 0 10 0\n\
   1: 00000000000000000000000001000000:1F90 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 61177 1 ffff8a2e0f1c2000 100 0 0 10 0\n\
   2: 0000000000000000FFFF00000100007F:0050 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 61180 1 ffff8a2e0f1c4000 100 0 0 10 0\n\
   3: 0000000000000000FFFF00000100007F:0050 0000000000000000FFFF0000020000C0:9C40 06 00000000:00000000 03:000001A2 00000000     0        0 0 3 ffff8a2e0f1c6000\n"
    )
}

fn row(r: &Listener) -> (String, u16, u64) {
    (r.addr.to_string(), r.port, r.inode)
}

#[test]
fn a_real_file_of_v4_gives_only_the_listening_sockets() {
    let got = parse_with(real_v4().as_bytes(), Family::V4, 100, Order::Little);
    let rows: Vec<_> = got.rows.iter().map(row).collect();
    assert_eq!(
        rows,
        [("0.0.0.0".into(), 22, 18221), ("127.0.0.53".into(), 53, 15972), ("127.0.0.1".into(), 5432, 20417)]
    );
    assert!(got.rows.iter().all(|r| r.family == Family::V4 && r.state == State::Listen && r.owner.is_none()));
    assert!(!got.truncated);
    assert_eq!(got.bad, 0);
}

#[test]
fn a_real_file_of_v6_gives_the_four_words_in_the_order_of_the_host() {
    let got = parse_with(real_v6().as_bytes(), Family::V6, 100, Order::Little);
    let rows: Vec<_> = got.rows.iter().map(row).collect();
    assert_eq!(rows, [("::".into(), 22, 18235), ("::1".into(), 8080, 61177), ("::ffff:127.0.0.1".into(), 80, 61180)]);
    assert_eq!(got.bad, 0);
    // The same text from a big-endian CPU prints each word in its order.
    let big = "0: 00000000000000000000000000000001:1F90 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000 0 0 7 1\n";
    let got = parse_with(big.as_bytes(), Family::V6, 100, Order::Big);
    assert_eq!(got.rows[0].addr, "::1".parse::<IpAddr>().unwrap());
    let little = parse_with(big.as_bytes(), Family::V6, 100, Order::Little);
    assert_eq!(little.rows[0].addr, "::100:0".parse::<IpAddr>().unwrap());
}

#[test]
fn a_line_that_does_not_parse_is_counted_and_the_others_stay() {
    let ok = "   0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 777 1 ffff 100 0 0 10 0\n";
    let cases: &[(&str, &str)] = &[
        ("a cut line", "   1: 0100007F:1F90 00000000:0000 0A 00000000:00\n"),
        ("a short address", "   1: 0100007:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000 0 0 5 1\n"),
        ("a sign in the port", "   1: 0100007F:+F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000 0 0 5 1\n"),
        (
            "a state that is not hex",
            "   1: 0100007F:1F90 00000000:0000 ZZ 00000000:00000000 00:00000000 00000000 0 0 5 1\n",
        ),
        (
            "an inode that is not a number",
            "   1: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000 0 0 x 1\n",
        ),
        ("no colon", "   1: 0100007F1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000 0 0 5 1\n"),
        (
            "a byte that is not UTF-8",
            "   1: \u{ff}\u{ff}00007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000 0 0 5 1\n",
        ),
    ];
    for (name, bad) in cases {
        let mut text = format!("{V4_HEAD}{bad}{ok}").into_bytes();
        if *name == "a byte that is not UTF-8" {
            text = [V4_HEAD.as_bytes(), b"   1: \xff\xff00007F:1F90 0 0A 0 0 0 0 0 5\n", ok.as_bytes()].concat();
        }
        let got = parse_with(&text, Family::V4, 100, Order::Little);
        assert_eq!(got.bad, 1, "{name}");
        assert_eq!(got.rows.len(), 1, "{name}");
        assert_eq!(got.rows[0].inode, 777, "{name}");
    }
    // A line over the bound of a line is bad, whatever it holds.
    let long = format!("{}\n", "7".repeat(MAX_LINE + 1));
    assert_eq!(parse_with(long.as_bytes(), Family::V4, 100, Order::Little).bad, 1);
    // An empty text and a header alone have no row and no fault.
    assert_eq!(parse(b"", Family::V4, 10), Parsed::default());
    assert_eq!(parse(V4_HEAD.as_bytes(), Family::V4, 10), Parsed::default());
}

#[test]
fn a_file_over_the_bounds_is_cut_and_says_so() {
    let one = "   0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 777 1 ffff 100 0 0 10 0\n";
    // Over the bound of the rows: the rows kept are at the bound.
    let text = one.repeat(10);
    let got = parse(text.as_bytes(), Family::V4, 4);
    assert_eq!((got.rows.len(), got.truncated), (4, true));
    let got = parse(text.as_bytes(), Family::V4, 10);
    assert_eq!((got.rows.len(), got.truncated), (10, false));
    // A bound of 0 keeps no row of a file that has one.
    assert_eq!(parse(text.as_bytes(), Family::V4, 0), Parsed { truncated: true, ..Parsed::default() });
    // Over the bound of the bytes: the cut line is dropped and not counted.
    let big = one.repeat(MAX_BYTES / one.len() + 5);
    let got = parse(big.as_bytes(), Family::V4, usize::MAX);
    assert!(got.truncated);
    assert_eq!(got.bad, 0);
    assert_eq!(got.rows.len(), MAX_BYTES / one.len());
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pod-hostprobe-listen-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn a_root_with_no_proc_gives_the_reason_and_no_tcp6_gives_the_v4_rows() {
    let root = temp("noproc");
    assert_eq!(listening_at(&root, 10), Err(Reason::NoProc));
    assert!(Reason::NoProc.to_string().contains("not mounted"));
    put(&root, "proc/net/tcp", &real_v4());
    let got = listening_at(&root, 10).expect("the v4 rows");
    assert_eq!(got.rows.len(), 3);
    assert!(got.rows.iter().all(|r| r.owner.is_none()));
    put(&root, "proc/net/tcp6", &real_v6());
    let got = listening_at(&root, 4).expect("both families");
    assert_eq!(got.rows.len(), 4);
    assert!(got.truncated);
    assert_eq!(got.rows[3].family, Family::V6);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_owner_is_the_lowest_process_that_holds_the_inode() {
    let root = temp("owners");
    put(&root, "proc/net/tcp", &real_v4());
    for (pid, comm, inode) in [(300, "sshd", 18221), (200, "init", 18221), (400, "pg", 20417)] {
        put(&root, &format!("proc/{pid}/comm"), &format!("{comm}\n"));
        let fd = root.join(format!("proc/{pid}/fd/3"));
        std::fs::create_dir_all(fd.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(format!("socket:[{inode}]"), fd).unwrap();
    }
    // A process with no readable fd directory, and a link that is no socket.
    put(&root, "proc/500/comm", "x\n");
    std::os::unix::fs::symlink("/dev/null", root.join("proc/400/fd/4")).unwrap();
    let rows = listening_at(&root, 10).unwrap().rows;
    let owned: Vec<_> = rows.iter().map(|r| r.owner.as_ref().map(|o| (o.pid, o.comm.as_str()))).collect();
    assert_eq!(owned, [Some((200, "init")), None, Some((400, "pg"))]);
    // An empty slice and a missing /proc are no fault.
    owners(&root, &mut []);
    let mut rows = parse(real_v4().as_bytes(), Family::V4, 10).rows;
    owners(&root.join("none"), &mut rows);
    assert!(rows.iter().all(|r| r.owner.is_none()));
    std::fs::remove_dir_all(&root).unwrap();
}

/// A listener of the test's own: its port, its inode and this process.
#[test]
fn a_listener_of_the_test_is_in_the_rows_with_its_inode_and_this_process() {
    pod_testkit::need_loopback!();
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port of the loopback");
    let port = listener.local_addr().unwrap().port();
    let fd = std::os::fd::AsRawFd::as_raw_fd(&listener);
    let link = match std::fs::read_link(format!("/proc/self/fd/{fd}")) {
        Ok(l) => l.to_string_lossy().into_owned(),
        Err(e) => return eprintln!("skipping, no /proc/self/fd: {e}"),
    };
    let inode: u64 = link.strip_prefix("socket:[").and_then(|s| s.strip_suffix(']')).unwrap().parse().unwrap();
    let got = match listening() {
        Ok(got) => got,
        Err(Reason::NoProc) => return eprintln!("skipping, no /proc"),
        Err(e) => panic!("{e}"),
    };
    let mine = got.rows.iter().find(|r| r.port == port && r.addr.is_loopback()).expect("the listener");
    assert_eq!((mine.inode, mine.family, mine.state), (inode, Family::V4, State::Listen));
    let owner = mine.owner.as_ref().expect("this process holds its own socket");
    assert_eq!(owner.pid, std::process::id());
    assert!(!owner.comm.is_empty());
    drop(listener);
    let after = listening().unwrap();
    assert!(after.rows.iter().all(|r| !(r.port == port && r.inode == inode)));
}

#[test]
fn a_socket_link_gives_its_inode() {
    use super::host::socket_link_inode;
    assert_eq!(socket_link_inode(b"socket:[123456]"), Some(123456));
    assert_eq!(socket_link_inode(b"pipe:[77]"), None);
    assert_eq!(socket_link_inode(b"/dev/null"), None);
    assert_eq!(socket_link_inode(b"socket:[x]"), None);
}

/// A stream gives each state, stops where its caller says, and counts a line
/// that does not parse; a table larger than [`MAX_BYTES`] is no fault.
#[test]
fn a_scan_gives_each_line_until_its_caller_stops() {
    let line = |state: &str, inode: u64| {
        format!("   0: 0100007F:07E6 00000000:0000 {state} 00000000:00000000 00:00000000 00000000 0 0 {inode} 1\n")
    };
    let long = format!("{}\n", "x".repeat(MAX_LINE * 2));
    let text = format!("  sl  local_address\n{}{}{long}{}", line("0A", 1), line("06", 2), line("0A", 3));
    let seen = |stop: u64| {
        let mut seen = Vec::new();
        let bad = scan(text.as_bytes(), Family::V4, |line| {
            seen.push((line.state, line.port, line.inode));
            line.inode != stop
        });
        (seen, bad.unwrap() > 0)
    };
    assert_eq!(seen(2), (vec![(0x0A, 2022, 1), (6, 2022, 2)], false));
    assert_eq!(seen(9), (vec![(0x0A, 2022, 1), (6, 2022, 2), (0x0A, 2022, 3)], true));
    let one = line("06", 7).into_bytes();
    let lines = MAX_BYTES / one.len() + 2;
    let mut count = 0;
    let table = std::io::BufReader::new(std::io::Cursor::new(one.repeat(lines)));
    let bad = scan(table, Family::V4, |_| {
        count += 1;
        true
    });
    assert_eq!((bad.unwrap(), count), (0, lines));
}
