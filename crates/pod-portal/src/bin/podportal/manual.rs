//! The exit codes and the manual of `podportal`, from the command tree of
//! its parser, read by `pod_manual::clap`.

use pod_core::Class;
use pod_manual::{Example, Exit, Group, Manual, Var, VarGroup};

/// The server stopped at a signal, or the command wrote its text.
pub const EXIT_OK: i32 = 0;
/// A usage error of the command line.
pub const EXIT_USAGE: i32 = 64;
/// An owner file is not valid.
pub const EXIT_DATA: i32 = 65;
/// An owner file does not exist.
pub const EXIT_NOT_FOUND: i32 = 66;
/// No server answers, or nothing listens on the port of an owner file.
pub const EXIT_UNAVAILABLE: i32 = 69;
/// A fault of the host inside the program.
pub const EXIT_INTERNAL: i32 = 70;
/// A port that this user cannot take, or a process that cannot be read.
pub const EXIT_PERMISSION: i32 = 71;
/// The log file cannot be made.
pub const EXIT_CANT_CREATE: i32 = 73;
/// The standard output took no text.
pub const EXIT_IO: i32 = 74;
/// A port in use, or a process that started again: try again.
pub const EXIT_TEMP: i32 = 75;
/// The answer at the status socket is not one of podportal.
pub const EXIT_PROTOCOL: i32 = 76;
/// The pair ended, or the relay refused its token.
pub const EXIT_REFUSED: i32 = 77;
/// The token, the pair or its file is not valid.
pub const EXIT_CONFIG: i32 = 78;
/// Another process listens, or the target is beyond the loopback.
pub const EXIT_POLICY: i32 = 79;
/// The old server hangs, and it was not ended.
pub const EXIT_HUNG: i32 = 81;

/// The exit code of a failure of `class`.
pub fn code(class: Class) -> i32 {
    i32::from(class.exit_code())
}

fn facts() -> pod_manual::Facts {
    let exits = vec![
        Exit::new(EXIT_OK, "ok", "The server stopped at SIGTERM or SIGINT, or the command wrote its text."),
        Exit::new(EXIT_USAGE, "usage", "A usage error of the command line."),
        Exit::new(EXIT_DATA, "data", "The owner file is not valid (owner_file_bad)."),
        Exit::new(
            EXIT_NOT_FOUND,
            "notfound",
            "The owner file does not exist (owner_file_missing), or the file of the pair.",
        ),
        Exit::new(
            EXIT_UNAVAILABLE,
            "unavailable",
            "No server answers at the status socket, the address cannot be used, or no process listens (no_listener). For node and connect: the relay is not available.",
        ),
        Exit::new(EXIT_INTERNAL, "internal", "The host gave the program no thread or no signal."),
        Exit::new(
            EXIT_PERMISSION,
            "permission",
            "This user cannot listen on the port, or cannot read the process of the owner file (owner_unreadable).",
        ),
        Exit::new(EXIT_CANT_CREATE, "cantcreate", "The log file cannot be made."),
        Exit::new(
            EXIT_IO,
            "ioerr",
            "A write to the standard output failed. For connect: the session ended after a byte of its input or output moved. A part of the bytes can have arrived.",
        ),
        Exit::new(
            EXIT_TEMP,
            "tempfail",
            "Try again: the port is in use (port_in_use), or the process of the owner file changed (owner_changed). For node: the relay has another node of the pair. For connect: no node is there, or it has no room.",
        ),
        Exit::new(EXIT_PROTOCOL, "protocol", "The answer at the status socket is not one of podportal."),
        Exit::new(
            EXIT_REFUSED,
            "refused",
            "The pair ended, its owner revoked it, or the relay refused its token. Do not start again.",
        ),
        Exit::new(
            EXIT_CONFIG,
            "config",
            "The token, its digest, the pair or its file is not valid, or the proxy cannot be used. Do not start again.",
        ),
        Exit::new(
            EXIT_POLICY,
            "policy",
            "The port has another owner (foreign_listener), or it is not on the loopback (beyond_loopback).",
        ),
        Exit::new(
            EXIT_HUNG,
            "hung",
            "With --kill-hung, the old server gave no answer (old_hangs). Its process is not proven to be the old server, or it did not end.",
        ),
    ];
    let var = |names: &[&str], meaning: &str| Var { used_by: "serve".to_string(), ..Var::reads(names, meaning) };
    let token = VarGroup {
        name: "The token".to_string(),
        vars: vec![
            var(&["PODPORTAL_TOKEN"], "The token. podportal removes the variable from its environment."),
            var(
                &["PODPORTAL_TOKEN_SHA256"],
                "The SHA-256 of the token, in 64 hex digits. podportal removes the variable from its environment.",
            ),
        ],
    };
    let road =
        |names: &[&str], meaning: &str| Var { used_by: "node, connect".to_string(), ..Var::reads(names, meaning) };
    let relay = VarGroup {
        name: "The way to a relay".to_string(),
        vars: vec![
            road(
                &["PODPORTAL_PAIR"],
                "The part of the pair, as JSON, in place of --pair-file. podportal removes the variable from its environment.",
            ),
            road(
                &["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy"],
                "The proxy to the relay: http://, https:// or socks5h://, with a user and a password where it needs them. The first one that is set counts.",
            ),
            road(&["NO_PROXY", "no_proxy"], "The hosts that need no proxy."),
            road(&["SSL_CERT_FILE"], "The PEM file of the CA certificates to trust, when --ca-file is not given."),
        ],
    };
    pod_manual::Facts {
        variables: vec![token, relay, pod_manual::pager::variables()],
        exits,
        ..pod_manual::Facts::default()
    }
}

const DESCRIPTION: &[&str] = &[
    "podportal takes WebSockets on a plain HTTP/1.1 port and copies each one to a TCP target that its start names. A client cannot name an address. TLS ends in front of podportal.",
    "Each target has a name. The path PATH/NAME or the header of --target-header selects a target. With no name, a connection goes to the first target.",
    "A target NAME=@FILE has an owner file: one JSON object with port, pid and start. start is field 22 of /proc/PID/stat, as text. podportal reads the file again for each connection. A supervisor writes a new file when the process starts again, and podportal does not start again. Write the new file beside the old one, then rename it.",
    "For an owner file, podportal checks that the process still has the start time. Then it checks that the process holds each socket that listens on the port, and that each one is on the loopback. When the target sets SO_REUSEPORT, another program of the same user can open a listener on the same address and take a login. Do not set SO_REUSEPORT on a target.",
    "With pid, an owner file can have more proofs, and each one must be true. comm is the name of the process. runs is a list of paths, and the process must run the file that is at one of them now. root_has is an object with at and is: the path at in the root of the process must be the same file or directory as the path is on this host. The field birth is another name of start.",
    "An owner file can name the program in place of the process. Then a new process of the program needs no new file. One form has port, exe and uid. The process must run the file that is at the path exe now, and it must have that user. When the file was deleted or replaced, the code is owner_changed until the process starts again. The other form has port and exe_sha256, the SHA-256 of the program in 64 hex digits. The user is then the one of podportal, or the one of uid. Name no interpreter and no shell, as each script runs the same program.",
    "Each request must carry the token. Give the token, or its SHA-256, in exactly one place: --token-file, --token-sha256-file, PODPORTAL_TOKEN or PODPORTAL_TOKEN_SHA256. No flag takes the token itself. --token-header names the header of the token. With --token-form hex, the header has 64 hex digits and the SHA-256 covers their 32 bytes.",
    "A refusal is a JSON object with error and message. The code forbidden is for a wrong token or a wrong Origin, and the answer does not say which one. not_websocket, unknown_target, busy and ahead_full are about the request and the limits. A request head that is too large or malformed gets not_websocket with no check of its token. Each line of the head ends with CRLF. An upgrade with a body or with two keys gets not_websocket too. One Content-Length of 0 is no body. The other codes are about the target: no_listener, foreign_listener, beyond_loopback, owner_file_missing, owner_file_bad, owner_changed, owner_unreadable and refused.",
    "Past --max-connections, a request gets 429 with the open connections, the limit and Retry-After. A connection that did not show a token takes no place of this limit. 64 of them wait at most, 5 seconds each. A new one then takes the place of the oldest one, which gets 503 with crowded.",
    "With --queue TIME, a login waits for a place for TIME before its 429. The oldest one gets the next free place. 256 logins wait at most. The status shows how many wait now. A stop refuses each one that waits.",
    "A client can open a connection ahead of its login. It asks with ?dial=lazy in the request, after the path. podportal checks the token, the Origin and the target name at once. It checks the owner and connects to the target at the first data of the client. An empty message is no data. The answer 101 then has the header X-Podportal-Dial: lazy. With no such header, the target is connected already.",
    "A connection that waits ahead has a place of its own (--max-ahead) and waits for --ahead-life at most. Past --max-ahead, a request gets 429 with ahead_full. The pings go on. The connection takes a place of --max-connections at its first data. When that is not possible, it gets a Close with the word of the refusal: 1013 for busy and owner_changed, 1011 for the others.",
    "At the end of --ahead-life, the Close has the code 1001 and the word ahead_over. A stop and a replacement end each connection that waits ahead at once with the code 1001. They do not wait for --drain. No byte of the client went to the target then, so the client can open the next connection.",
    "With --resume TIME, a session can go on after its WebSocket broke. The client asks with ?session=new in the request, and the answer 101 has the header X-Podportal-Session: pod-session.v1. When the WebSocket breaks, podportal keeps the connection to the target for TIME. The session takes no place of --max-connections until its client is back. As many sessions as --max-connections wait at most: with one more, the session that waited the longest ends, and its client reads away_full. The client comes back with ?session=resume and proves that the session is its own. Each side then sends the bytes that the other side did not get. The token, the Origin and the target name are checked each time. A client that does not ask has a plain connection. Give more TIME than the longest silence of the line. Each end holds 4 MiB and its pipes at most, so a program that writes more into the silence waits until the client is back. The client must reach the same podportal: a server that replaced it does not know the session. The status shows the sessions whose client is away.",
    "Each binary message has the bytes of one read of the target, at most 256 KiB. There is no compression. podportal sends a ping each --ping. A client that sends nothing for --dead-after, no pong either, loses its place. It gets the close code 1001 with the word client_dead. When podportal itself stood still, as on a paused machine, each client has its whole time again.",
    "When a target takes no bytes, the buffers of the sockets fill first, with some MB. Until then, podportal reads its client, and the client gets its pongs. After that, the client gets no pong. The pings of podportal go on at all times. A client that counts each byte as life can thus wait, and still notice a dead network.",
    "podportal counts what the target acknowledged. When bytes wait and the target acknowledges none for --stall-after, podportal ends the connection with the close code 1011. The log then has the reason target_stalled, and the status shows it as the last error of the target. A target that acknowledges slowly keeps its connection. A kernel acknowledges in parts of up to 1/16 of its receive buffer. With MB that wait, a target that reads less than 0.5 KB in a second can thus stall. Give --stall-after 15m for such a target.",
    "A client that sends nothing while its target takes no bytes loses its place too, a quarter to a half of --dead-after later. For that, podportal reads what the client sent into memory. It has 12 MiB for all such clients. It takes more, 384 MiB at most, when that is a quarter of the free memory or less. When the memory is full, the next client waits until one ends, for some rounds of --dead-after. A client with more to read than its memory keeps its place until --stall-after.",
    "A client that does not acknowledge its bytes for --dead-after, as on a network that is gone, loses its connection. The place is free some seconds after the next ping. A client that lives and reads slowly keeps its place.",
    "At the start, podportal compares the memory that its connections can need with the memory limit of its cgroup. When the limit is smaller, the log has one line portal.memory with the values of --max-connections and --max-message that fit.",
    "The end of one side ends the other side. The bytes that came before the end still go out, for 5 seconds at most.",
    "At SIGTERM or SIGINT, podportal frees its port at once. Open connections go on for --drain and then get the close code 1001. A second signal ends podportal at once.",
    "With --log-file, podportal opens the file again at SIGHUP. For logrotate, rename the file and send SIGHUP to each podportal that writes it, also to one that ends after a replacement. A file that cannot be opened gives the line portal.log_kept in the old file, which podportal then keeps. Without --log-file, SIGHUP ends podportal at once.",
    "To replace a server, start the new one with the same --listen and --status-socket, and with --replace. Do not stop the old one first. The new server gets the listener of the old one, so no connection is refused or lost. The old server stands by for 5 seconds when the new one has the same path, token, Origins and targets. When the new one dies in that time, the old one serves again. It never brings back a token that the new one ended. When more servers replace each other in that time, the last one that lives serves. After that, it goes on for its own --drain and ends with the exit code 0. Its supervisor must not start it again. The first signal after the replacement changes nothing: the old server ends already, and its connections keep their time. The second signal ends it at once.",
    "Only a program that can open the status socket can replace the server. The socket has the mode 0600. No other program can bind the port beside the server. When a replacement fails, the log has the line portal.not_replaced, and the old server goes on. The new one then tries the port itself.",
    "An old server that hangs gives no answer, and --replace alone then ends with port_in_use. With --kill-hung TIME, podportal ends the old server when it gives no answer for TIME. The log has the line portal.hung_ended. podportal does so only when the process is proven to be the old server. The kernel names it for the status socket, and it has the same user. It holds the port, and its command line is podportal serve with the same --status-socket. Its start time did not change during the wait. In each other case, podportal ends with the exit code 81 and changes nothing. A machine that stands still for longer than TIME makes a good server look like one that hangs. This needs Linux 5.3.",
    "With --supervise, podportal starts a parent, which starts the server again when it dies. The parent holds the port and accepts nothing, so connections wait and none is refused. It holds no token and no connection. The first pause is 50 ms. It doubles up to 5 seconds while servers die in less than one second. The log has the line portal.starts_again.",
    "SIGTERM or SIGINT to the parent frees the port at once and stops the server, with its --drain. A second signal ends the server at once. The parent ends with the exit code of the server. That code is 128 and the number of the signal when a signal ended the server and it does not start again. A server that cannot start ends the parent too. A new server with --replace that dies three times in a row leaves the port to the old one. The log then has the line portal.gives_up.",
    "With --wait-port, a server waits for a port that another program has. Without it, the server ends at once with port_in_use.",
    "podportal node is for a machine that no WebSocket from outside can reach. It connects to the relay of a pair and waits. Each session of an operator is one connection to the target of --to or --to-owner. An owner file is read and checked again for each session, so a new process of the target needs no new pair. A session goes on over a new link when its link is lost, for --keep at most, and no byte is lost or repeated. The node ends with the exit code 77 when the pair ends or its owner revokes it.",
    "The pair is one JSON object from the program that made it. Give the node the node's part alone: with it, a machine cannot reach the other pairs of the owner. A renewal of the pair is a task of the node, and a pair with a fixed end keeps that end. With --json and in --status-file, expires is the end of the pair now, in milliseconds since the epoch.",
    "podportal connect carries one session on its standard input and output. Each exit code but 0 and 74 is a promise: no byte of the input was read, and none was written to the output. The caller can then take another way with the same streams. After the first byte moved, each failure has the exit code 74, and its line has cause= with the word of the cause.",
    "podportal connect reads its input while it connects. The first line of an SSH client goes with the opening of the session, which saves a round trip. So a failure to start is a 74 when the client wrote its line. With --hold-stdin, podportal reads nothing before the node took the session. Use it when you have a second way for the same streams.",
    "podportal node and podportal connect write no name of the relay, no name of a proxy and no token.",
    "podportal status asks the server at its --status-socket. The server that starts last has the path. podportal check-owner does the check of one owner file and writes its code.",
];

fn s(t: &str) -> String {
    t.to_string()
}

/// The manual of the command tree `cmd`.
pub fn manual(cmd: clap::Command) -> Manual {
    let mut m = pod_manual::clap::read(cmd).with_help_flags();
    m.version = env!("CARGO_PKG_VERSION").to_string();
    let epoch = option_env!("SOURCE_DATE_EPOCH").and_then(|s| s.trim().parse().ok());
    m.date = epoch.map(pod_manual::model::date_of).unwrap_or_default();
    m.description = DESCRIPTION.iter().map(|p| s(p)).collect();
    m.facts = facts();
    let example = |command: &str, meaning: &str| Example { command: s(command), meaning: s(meaning) };
    m.examples = vec![
        example(
            "podportal serve --target vm=127.0.0.1:2022 --token-file /run/portal/token",
            "Serve one target at /ws, with the token in Authorization.",
        ),
        example(
            "podportal serve --target vm=@/run/portal/vm.json --target host=127.0.0.1:2222 --target-header X-Plane --token-header X-Lease-Token --token-sha256-file /run/portal/token.sha256 --status-socket /run/portal/status.sock",
            "Serve two targets, one with an owner file, and a status socket.",
        ),
        example(
            "podportal serve --target vm=127.0.0.1:2022 --token-file /run/portal/token --status-socket /run/portal/status.sock --replace --drain 7d",
            "Take the port of the server that runs. That server then ends after its own --drain.",
        ),
        example(
            "podportal serve --target vm=127.0.0.1:2022 --token-file /run/portal/token --status-socket /run/portal/status.sock --replace --kill-hung 2s --supervise",
            "Take the port, also of a server that hangs, and start the server again each time that it dies.",
        ),
        example(
            "podportal node --pair-file - --to 127.0.0.1:2222 --to-owner /run/portal/sshd.json --keep 60s --json",
            "Be the node of the pair on the standard input, for one certified process.",
        ),
        example(
            "podportal connect --pair-file /run/portal/operator.json",
            "Carry one session to the node of the pair, as the ProxyCommand of an SSH client.",
        ),
        example("podportal status --socket /run/portal/status.sock --json", "Write the state of the server as JSON."),
        example("podportal check-owner /run/portal/vm.json", "Check the process of one owner file."),
        example("podportal man --no-pager serve", "Write the section of podportal serve, with no pager."),
    ];
    m.see_also = vec![s("https://github.com/PodUtils/podcrates")];
    if let Some(root) = m.commands.iter_mut().find(|c| c.path.is_empty()) {
        root.lead = vec![
            example("podportal serve --target NAME=127.0.0.1:PORT --token-file FILE", "Serve one target."),
            example("podportal man", "Read the manual."),
        ];
        let group =
            |title: &str, words: &[&str]| Group { title: s(title), commands: words.iter().map(|w| s(w)).collect() };
        root.groups = vec![
            group("Serve WebSockets", &["serve"]),
            group("Use a relay", &["node", "connect"]),
            group("Look at a server and its targets", &["status", "check-owner"]),
            group("Read the manual", &["man"]),
        ];
    }
    m
}

/// The documents of `llms.txt`. Their text is not in the binary.
#[cfg(test)]
pub fn docs() -> Vec<pod_manual::llms::Doc> {
    vec![pod_manual::llms::Doc {
        path: s("README.md"),
        meaning: s("The server: its answers, its owner files, its memory and the library under it."),
        body: String::new(),
    }]
}

/// The base of the links of `llms.txt`.
#[cfg(test)]
pub const DOCS_BASE: &str = "https://github.com/PodUtils/podcrates/blob/main/crates/pod-portal/";
