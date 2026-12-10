# pod-hostprobe

The probes of a Linux host, and the raw system calls under them. A probe
runs the operation that a caller needs, in a disposable child, and
records the errno of the kernel. Four rules:

1. Each probe runs in a disposable child: `clone(2)` with no `CLONE_VM`,
   and a new start of `/proc/self/exe` with a private argument.
2. A probe records the errno, never a boolean.
3. "Could not run" is a third state (`Skip`), and it never reads as
   "denied".
4. The controls run with the bogus-argument discriminator in the same run,
   so that a probe that stops to discriminate says so.

The crate is Linux only (`#![cfg(target_os = "linux")]`): on another
target it is empty, and a binary of the other targets still links it. It
uses no libc wrapper: the numbers of the calls and the layouts of the
kernel structs come from `syscalls` and `linux-raw-sys`, and on mips,
mips64, s390x, powerpc and powerpc64 (where `syscalls` does not build on
stable Rust) from `linux-raw-sys` with a trap of its own (powerpc64 and
s390x; mips and 32-bit powerpc refuse to compile).

## API

| Item | What |
| --- | --- |
| `Settings` | `child_flag`, `child_name` (the private argument and the `argv[0]` of a probe child), `directory_setting` (the setting that the messages of `space` and `exec` name, or none), `emulator` (the path of the emulator that the machine legs run; `None`, the default: `qemu-system-x86_64` on `PATH`; `with_emulator(path)` sets it; the text of a leg names the path, and a path with no file reads "no emulator at PATH"), `scratch` (the absolute base directory of the scratch files of the rows `mknod`, `chown` and the exec of a file; `None`, the default: `/tmp`; `with_scratch(dir)` sets it) |
| `run(&Settings, candidates) -> Findings` | the whole set: one child for each row of `probes::PROBES`, the identity, the write probes |
| `run_child(name, &mut dyn Write) -> i32` | the work of a child: the binary calls it when its first argument is `Settings::child_flag` |
| `Findings` | the rows, `identity`, `writable`, `self_exe` |
| `verdict` | `Verdict` (`Ok`, `Denied`, `Skip`), `Outcome` (`value(key)`: an item of the reason of a row of a fact), `items` (the reason of a row of a fact: `KEY VALUE` items with `; ` between them), the wire line `pod-hostprobe/1` (`encode`, `decode`), `Outcome::row` (the row format of the Go reference instrument) |
| `child` | `Spawner`: `clone_accepted`, `run_probe` |
| `probes` | `PROBES` (109 rows: census, attribution, machine, supervise), `Kind` (`Clone`, `Child`, and `Here`: the body in the probe process, for `readlink(/proc/self/exe)` alone), `Probe::measure` (runs a row as its kind says), `Group`, `find`, `USERNS_LEG` (the namespace rung through a user namespace: the sequence of `userns::enter`, then `unshare(CLONE_NEWNS)`, `/` private and a tmpfs on `/tmp`; the denial names the refused call), `MACHINE_LEGS`, `SUPERVISE_LEGS`, `SUPERVISION_LEGS`, `chroot_usable`, `ptmx_usable`, `fuse_usable`, `PTMX`, `FUSE` |
| `select` | `Rung` (`word`, `requirement`, `must_never_claim`), `Strictness`, `Rejection`, `Selection` (`choose`, `meets`, `exit_code`, `STRICT_FLOOR`), `Provides`, `control_rows`. The namespace rung needs a mount namespace and a mount in the user namespace of the caller, or the leg `USERNS_LEG`; `Provides::namespaces` is `mount-only`, or `user+mount` where only the leg passes |
| `subid` | `find(bytes, name, id)` (the first range `Range { start, count }` of a user name or a uid in a file of subordinate ids; a comment line and a range of count 0 are passed over; a byte that is not UTF-8, a line that is not `NAME:START:COUNT` of decimal numbers and a range past the last id refuse the whole file), `read(path, name, id)` (the range, or the words of why there is none), `SUBUID`, `SUBGID`, `user_name(passwd, uid)`, `tool(name, path)` (`newuidmap`, `newgidmap`: the first executable file in `PATH`, or in `TOOL_DIRS`, `/usr/bin`, `/usr/sbin`, `/bin` and `/sbin`, where `PATH` is empty or not set) (PodUtils/podvm#754) |
| `wire` | `try_wire() -> Attempt { wire, tun, veth }` (the TUN, else a veth pair, in the network namespace of the caller: the attempt of `pod-hold`, and the body of the row `netns wire`), `Kind::{Tun, Veth}` (`word`), `newlink_request`, `netlink_error`, `GUEST_MAC`, `TUNSETIFF`, `loopback_up()` (`lo` of the network namespace of the caller up, with no allocation: the child of `pod-enter` and `pod-hold` call it). `pod-hold` builds its veth pair with the same request |
| `userns` | `Maps` (`new(uid, gid)` and `of_caller` map to 0; `with_inside((uid, gid), uid, gid)` and `of_caller_inside((uid, gid))` map to the ids inside; `uid_line`, `gid_line`), `map_line(inside, id)` (`<inside> <id> 1`), `enter(&Maps)`, `Step` (`name`), `is_initial_map(text)` (the `uid_map` of the initial user namespace, one line `0 0 4294967295`), `of_lines(uid_line, gid_line)` (maps of more lines that a holder of `CAP_SETUID` writes; `identity()` is one), `of_range((uid, gid), [uids, gids], [newuidmap, newgidmap])` (`0 UID 1` and `1 START COUNT`, which the tools write; `tools()`): the user namespace of a caller with no capabilities, as `unshare -Ur` makes it, async-signal-safe after the fork; the namespace rung of `pod-enter` and the leg call the one sequence; the probe legs map to 0, the rung to `Plan::userns_ids` of `pod-enter` |
| `report` (feature `report`) | `write(&Findings, &Selection) -> String`, `read(&str) -> Result<(Findings, Selection), ReadError>`, `SCHEMA`, `ReadError` (`Form`, `Version`, `UnknownRow`, `DuplicateRow`, `Word`, `DenialWithoutErrno`); `schema() -> serde_json::Value` and `SCHEMA_ID` (feature `schema`): the JSON object of one run and its JSON Schema (see "The report") |
| `mounts` | `Mounts`: create, configure, attach, use; `summary`, `capability_note` |
| `net` | pure parsers of the networks of a host; no file is read but by `Dmi::read`. `resolv(text) -> Resolv` (`nameservers`: each `Nameserver { ip, zone }` in order, `search` of the last `search` or `domain` line, `options`, `invalid`: the `nameserver` lines with no address; `used()`: the first `MAXNS` = 3); `routes_v4(text)` and `routes_v6(text)` (each `Route { dest, prefix, gateway, device, flags, metric }` of `/proc/net/route` and `/proc/net/ipv6_route`; a mask with a hole, a short line or a bad word is passed over), `Route::is_default` (prefix 0, up, no reject), `Route::is_connected` (up, no next hop, no reject, cache or local entry, not `lo`), `connected(&routes)`; `cloud::Dmi` (`read(dir)`, `cloud()`, `row()`), `cloud(dir)`, `Cloud` (AWS, GCP, Azure, OCI, Alibaba Cloud, DigitalOcean, Hetzner, Vultr, UpCloud, Scaleway, Akamai, Exoscale, OpenStack), `cloud::TABLE` (each row with its source). `probes::network::{nameservers, default_v4, default_v6}` and `pod_dns::route::default_route_in` use these parsers |
| `machine` | `assess`, `Assessment`, `Profile` (`Full`, `Tcg`), `Leg`, the leg names, `accelerators_in`. The KVM leg opens `/dev/kvm`, then asks the device for a guest of the build's architecture (`KVM_GET_API_VERSION`, `KVM_CREATE_VM`, then `KVM_GET_SUPPORTED_CPUID` on x86_64 or `KVM_ARM_PREFERRED_TARGET` on aarch64): a device that QEMU user mode passes through from another architecture is a denial with `ENOTTY` or `EINVAL` and the reason (PodUtils/podvm#407). `Assessment::refusal` is one sentence with its verdict (`machine tier refused: LEG; LEG`): a printer adds no verdict word before it |
| `supervise` | `assess` (the mediation legs), `assess_supervision` (the lifecycle legs), `Assessment`, `Leg`. `Assessment::refusal` has the same shape (`supervise tier refused: LEG; LEG`) |
| `identity` | `Identity`, `read`, `is_single_id_map`, `ConfinementKey`, `confinement_key(&Identity, &Interpreter)` |
| `interp` | `detect(is_set) -> Interpreter`, `QEMU_VARS`, `qemu_comm`: is an emulator in the way (a variable of qemu-user, the name `qemu-*` of the process, or a `binfmt_misc` registration of this machine) |
| `binfmt` | `registrations`, `registrations_in`, `find_for_header`, `Registration` (`selects`), `elf_header`, `SELF_MACHINE`, `SELF_HEADER`, `BINFMT_DIR` |
| `writable` | `candidates(named)`, `probe(candidates)`, `WriteProbe`, `FIXED`, `VARIABLES` |
| `cgroup` | `probe() -> Leg`, `assess(magic, membership, root, writable)`, `Leg` (`own`, `verdict`), `Delegation` (`Delegated { path, controllers, enabled }`, `None(Reason)`; `words`, `is_delegated`), `Reason` (`NoMount`, `NotCgroup2`, `NoMembership`, `NotWritable`, `MissingControllers`), `ROOT`, `WANTED`, `CGROUP2_SUPER_MAGIC`: the nearest directory at or above the cgroup of the process that the user can write (a `mkdir` and `rmdir` of a child, an open of `cgroup.subtree_control` for write) with the controllers `memory`, `cpu` and `pids`, or the reason that there is none. It writes no limit (PodUtils/podvm#390) |
| `cgroup::leaf` | `probe() -> Result<Place, Refusal>` (the leg of `cgroup::probe`, then `assess` with `dry_enable`: it writes no controller), `decide(leg, root, needed, holds, enable)` (the directory of the leaf of a run for the controllers `needed`: the delegated directory, or its parent where the directory holds a process; never the root of the hierarchy), `assess(leg, root, holds, enable)` (`decide` with the controllers of `WANTED` that the directory offers), `dry_enable(dir, needed)`, `holds_process(dir)` (`cgroup.procs` names a process), `refused_write(control, words, err)` (`EACCES` and `EPERM`: `other-owner`; `EBUSY`: `holds-process`), `Place` (`dir`, `home`, `controllers`), `Refusal` (`why`, `detail`: one line), `Why` (`ALL`, `word`: `no-mount`, `cgroup-v1`, `no-membership`, `no-write`, `missing-controllers`, `root`, `holds-process`, `other-owner`, `controllers-refused`), `Enable`; `cgroup::words_in(file)` (the words of a control file) |
| `kvm` | `backend() -> Backend`, `backend_at(sys, x86)` (the module that gives `/dev/kvm`, from `SYS/module`: `kvm_pvm` wins over `kvm_intel` and `kvm_amd`; none of them is `Unknown`; a host that is not x86_64 is `Hardware("kvm")`), `Backend` (`Hardware(module)`, `Pvm`, `Unknown`; `word`, `module`), `grade(kvm, backend)` (`emulated_vm`, `hardware_vm`, `pvm_vm`, `unknown_vm`), `says(backend)`. The node of `kvm_pvm` and of hardware KVM is the same, so a guest under PVM never has the grade `hardware_vm` |
| `net::listen` | the listening TCP sockets of a host. `parse(text, Family, bound) -> Parsed` and `parse_with(text, Family, bound, Order)` are pure: they take the bytes of `/proc/net/tcp` (`Family::V4`) or `/proc/net/tcp6` (`Family::V6`) of any host, for example the output of `cat` over `sh` on a remote host, and keep only the state `0A` (LISTEN) as `Listener { family, addr, port, state, inode, owner }`. `Order` is the byte order of the CPU that printed the text (the kernel prints each 32-bit word of an address as a number of its own CPU; `Order::HOST` is the default). The bounds: `bound` rows (`MAX_ROWS` = 4096 for `listening`), `MAX_BYTES` = 8 MiB of text (the part after the last whole line below it is dropped) and `MAX_LINE` = 512 bytes for one line. `Parsed { rows, truncated, bad }`: `truncated` is set when a row or text past a bound was not kept; `bad` counts the lines that do not parse (a cut line, a long line, a field that is not hex or a number), which the parser passes over. `host::listening() -> Result<Listening, Reason>` reads both files of this host (`Listening { rows, truncated, bad }`: IPv4 rows, then IPv6 rows) and sets the owner of each row with `host::owners`: the lowest process id whose `/proc/PID/fd` has a link `socket:[INODE]` of the row, with its `comm` as `Owner { pid, comm }`, and none where no `fd` directory is readable. `Reason::NoProc` is no `/proc/net/tcp` (no `/proc`), `Reason::Denied(errno)` and `Reason::Failed(text)` are a failed read; a host with no `/proc/net/tcp6` gives the IPv4 rows. `host::listening_at(root, bound)` reads under another root. With the feature `report`, the row types serialize (serde); the report has no row for them (`schemas/hostprobe-report.v1.schema.json` does not change). `pod_testkit::listener::own_listener` uses `parse`, and T-1663 (`pod-sysinfo`) reads it |
| `pvm` | `route_of(Names, kernel, modules) -> Route` (the values of the two settings of the caller; the crate reads no variable), `Names` (`kernel`, `modules`: the names of the settings, for the messages), `Route` (`Ready { kernel, tree }`, `Unset`, `Incomplete(why)`), `tree(dir)` (the directory of one release of modules: `dir`, `dir/RELEASE` or `dir/lib/modules/RELEASE` with `modules.dep`; two releases or none is a refusal), `refusal(Names)`, `line(Names, &Route)`: the route of the kernel and the modules of the PVM tier. It boots nothing: a run of the tier is a guest of TCG (`emulated_vm`) |
| `hostfacts` | `read()`, `read_at(&Roots)` -> `HostFacts`, `Roots { proc, sys }`, `HostFacts::rows()` -> `Row { name, value, source }`, `HostFacts::pvm()` -> `Readiness`: the facts of a host that change a rung or its speed, each read from `/proc` and `/sys` with no privilege and no side effect (a file that is missing is `None` or `not read`, never a guess). Rows: `cpu.level` (`Level` x86-64-v1 to v4 from the flags of `/proc/cpuinfo`; `not x86-64` with no flag `lm`), `cpu.flag.*` (`hypervisor`, `avx2`, `fsgsbase`, `rdtscp`, `cx16`, `cpuid_fault`, `fred`), `disk.NAME.rotational` (`/sys/block/NAME/queue/rotational`; `Disk::rota_override` marks a virtio disk with the flag set, which a QEMU setting can force), `cmdline.*` (`pti`, `fred`, `nokaslr`, `mitigations`, `audit`, `zswap.enabled`, `zswap.compressor`; `Cmdline::value`, `is`), `vuln.NAME` (each file of `devices/system/cpu/vulnerabilities`, with `Vuln::mitigated`; `spec_rstack_overflow` and `tsa` are SRSO and TSA), `zswap.enabled`, `zswap.compressor`, `zswap.zpool` (`/sys/module/zswap/parameters`), `audit.compiled` (`/proc/self/loginuid`), `audit.cmdline` and `audit.rules` (always `not read`: the count needs the audit netlink and `CAP_AUDIT_CONTROL`), `pvm.ready`. `Readiness` (`loaded`, `missing`, `ready()`, `reason()`): ready where `kvm_pvm` is loaded, or where the flags `PVM_FLAGS` (`fsgsbase`, `rdtscp`, `cx16`) are there, `fred=off` is set on a CPU with FRED, and `pti=off` is set on a host whose `meltdown` reads `Mitigation: PTI`; the missing items are in the reason. `nokaslr` is not a requirement |
| `isolation` | `Isolation { user, pid, proc, net }` with `User::{None, Identity, Range}`, `ProcForm::{Fresh, Bound, None}`, `Net::{Shared, Private}`; `of_rows(&Findings, Rung)`, `Findings::isolation(Rung)`, `of_ladder_rung`, `Isolation::{NONE, GUEST}`. A pure function of the rows: it runs no probe. It is what a host can open, not what an entry opened (`select::Opened`). The namespace rung gives `proc` `fresh` where a fresh proc mounts (`pid` true where it mounts in a new PID namespace), `bound` where only `bind(/proc)` works (`pid` false: no entry binds the host's `/proc` in a PID namespace), else `none`; `user` `range` where a user namespace can be made and the caller is root or has a usable range and both map tools, `identity` where only the caller maps, else `none`; `net` `private` where the row `netns wire` is `ok` (a TUN or a veth pair works in a new network namespace of a new user namespace; a run with no such row reads `open(/dev/net/tun, O_RDWR)`), else `shared`. A guest rung gives `GUEST`; `chroot`, `userland`, `supervise` and `interpose` give `NONE`. `Selection::isolation` is the answer of the selected rung, and `Assessed::isolation` the answer of each available rung of the ladder (`rungs[].isolation` of `hostprobe-ladder.v1`) |
| `ladder` | `Ladder::of(&Facts, minimum) -> Ladder` (each rung of a box with its assessment, ranked, and the `selected` rung), `Ladder::select(rungs, minimum)` (the first available rung at or above the minimum grade), `Ladder::refusal` (one line: the minimum and each rung with its grade and reason), `assess`, `rank`, `grade_of`, `Facts` (`findings`, `backend` of `kvm::backend`, `pvm` route of `pvm::route_of` and `pvm_names`, and `incus`, `runsc`, `gvx`, `uml`: what the caller found, `Found::{Yes, No, NotProbed}`), `Assessed` (`rung`, `available`, `isolation_grade`, `reason`, `fix`: no reason and no fix where available), `Rung` (`machine/kvm`, `machine/pvm`, `tcg`, `incus`, `runsc`, `gvx`, `uml`, `namespace`, `overlay-chroot`, `userland`; `ALL`, `word`, `of_word`), `Grade` (`hardware_vm`, `unknown_vm`, `pvm_vm`, `emulated_vm`, `isolated_container`, `cooperative_only`, strongest first; `ALL`, `word`, `of_word`, `meets`, `of_backend`), `fix` (the fix texts: each names a capability, a device, a setting of the kernel or a command, never a package manager, and ends with its fact in parentheses), `RUNSC_ROW`, `UML_TRACE_ROW`, `NAMESPACE_ROWS`, `CHROOT_ROWS`, `EXEC_ROWS`. It runs no probe: it reads the rows of one run and the facts of the caller. The rank is the grade, then the order of `Rung::ALL` (C1734, C1735). `ladder::gvx` (`found(path, &Outputs { version, info, run_help }) -> Found`: the three texts of `rungvx --version`, `rungvx info` and `rungvx run --help` become the fact of the rung `gvx`; it needs the line `Available Backends` with `systrap` and the flags `-link-socket` and `-allow-bind-attach` of the pin, and no user namespace; `version_of`, `FLAGS`; the caller runs the binary). The grade of `gvx` is `isolated_container` and its isolation is `GUEST` (the netstack of gVisor with the NAT of its own). `ladder::wire` (feature `report`): `write(&Ladder)`, `read(&str)`, `SCHEMA`, `ReadError`; `schema()` and `SCHEMA_ID` (feature `schema`): `schemas/hostprobe-ladder.v1.schema.json` (C1736) |
| `usage` | `Meter` (`open(v2, v1_memory, v1_cpuacct)`, `v2(dir) -> Result<Meter, Failure>`, `v1_memory(dir)`, `v1_cpu(dir)`, `note`, `version`, `read() -> Usage`), `Usage` (`cpu_usec`, `peak_bytes`, `oom_kills`: each an `Option`; `why`: the reason of each `None`), `Version` (`V2`, `V1`), `read(v2, v1_memory, v1_cpuacct)`, the parsers `cpu_usec_v2`, `cpu_usec_v1` (nanoseconds, rounded down to microseconds), `bytes`, `oom_kills_in`, and `oom_kills_of(dir)`: the CPU time, the peak of memory and the OOM kills of a cgroup at the end of a run. The files stay open and each read starts at offset 0. cgroup2 serves only where its memory controller is there (`memory.events`), else cgroup v1: on a host with both versions, a cgroup2 with no controllers gives the `cpu.stat` of the host (PodUtils/podvm#650). `Mounts` (`v2`, `v1_memory`, `v1_cpuacct`: each an `Option<PathBuf>`; `of(text)`, `of_with(text, magic)`, `of_host() -> Result<Mounts, Failure>`, `meter()`), `MOUNTINFO`, `MAX_LINES`, `MAX_LINE`: the three directories of `Meter::open` from the text of `/proc/self/mountinfo`. Use it where the process cannot mount cgroup itself (an AppArmor profile that allows a mount of cgroup only under `/sys/fs/cgroup`) and the host or the container manager mounted it: `Mounts::of_host()?.meter()`. A line counts where its root is `/` (a sub-tree is another cgroup), its mount point is absolute after the octal escapes are undone, and `statfs(2)` of the point gives the magic of its kind (a tmpfs over the point hides it); `memory` and `cpuacct` are whole items of the super options; the last line of a kind that counts wins. At most `MAX_LINES` lines are read, and a line over `MAX_LINE` bytes does not count (PodUtils/podvm#659) |
| `space` | `read`, `require(&Settings, ...)`, `choose`, `file_ceiling`, `dir_bytes`, `mib`: blocks and inodes before a write |
| `exec` | `probe_dir_exec(&Settings, dir)`, `try_exec`: can a file created under a directory execute. On `EACCES` the detail reads the `noexec` flag of the mount (`statfs`): only a `noexec` mount gets the move off the filesystem; a mount that is not `noexec` names a policy on the path or on the file (an LSM, a seccomp filter, a sandbox); a flag that cannot be read names both |
| `sys` | the raw system calls: `Errno`, the `SYS_*` numbers, the constants, `CBuf` (`new` of a text, `from_bytes` of a name that need not be UTF-8), the wrappers, `clone_fork`, `shed_after_fork`, `close_in_children` (the shed in a child clears each slot after its close, so a second `clone_fork` closes no number that the child used again); `pidfd_send_signal` (a signal that a reaped process answers with `ESRCH`, never a process that got its pid); `sigblock(set, &mut old)` (block any set in the calling thread; `sigrestore` gives the earlier mask back), `signalfd(set)`, `sigbit(sig)`, `SIGHUP`, `SIGQUIT`; `PROXIED_SIGNALS`, the one list of the signals that each relay of a payload blocks and gives to it (SIGHUP, SIGINT, SIGQUIT, SIGUSR1, SIGUSR2, SIGTERM, SIGALRM and SIGPWR, as docker's `--sig-proxy` with no tty), `proxied_forwards(signo, code)` (its rule: SIGINT and SIGQUIT only from a process, `ssi_code` 0 or less), `sigblock_proxied(&mut old)` (the block of the list for each thread of a relay) and `signalfd_proxied()`; each signal call takes signals 1 to 64 as a `u64` and gives the kernel its `kernel_sigset_t` word by word (`to_kernel`, `from_kernel`, `SIGSET_BYTES`: 16 bytes on mips), and `SIG_BLOCK`, `SIG_SETMASK`, `SIGCHLD`, `SIGINT`, `SIGTERM` and `SFD_CLOEXEC` come from `linux_raw_sys` for the architecture (mips and sparc differ); the errno numbers (`EPERM` to `ELOOP`, `Errno::name`) and the open flags (`O_RDONLY` to `O_NONBLOCK`) come from `linux_raw_sys::errno` and `linux_raw_sys::general` for the architecture (`sys/numbers.rs`; a constant assertion checks the values of mips and sparc); `mount_data` is `mount(2)` with the data of the file system; `fgetxattr` and `fsetxattr` read and set an extended attribute through a descriptor, and `lsetxattr` sets one by a path with no follow of its last component (a symlink); `statfs` gives `Statfs { f_bsize, f_blocks, f_bavail, f_bfree, f_files, f_ffree, f_flags, f_type }` (`f_bfree` holds the blocks that the file system keeps for root, `f_bavail` does not) from the `struct statfs64` of the kernel on each target (`statfs64(2)` on a 32-bit target), with `Statfs::flag` and the mount flags `ST_RDONLY`, `ST_NOSUID`, `ST_NODEV`, `ST_NOEXEC`, `ST_SYNCHRONOUS`, `ST_VALID`, `ST_MANDLOCK`, `ST_NOATIME`, `ST_NODIRATIME`, `ST_RELATIME`, and the magics `OVERLAYFS_SUPER_MAGIC` and `PROC_SUPER_MAGIC` of `f_type`. The ids of a thread (`sys/ids.rs`): `drop_groups` (`setgroups(0, NULL)`), `set_gid_all` (`setresgid`), `set_uid_all` (`setresuid`); the capability sets (`sys/caps.rs`): `capget`, `capset`, `capbset_drop`, `capbset_read`, `ambient_clear`. Landlock (`sys/landlock.rs`): `landlock_abi`, `landlock_create_ruleset`, `landlock_add_path_rule`, `landlock_add_port_rule`, `landlock_restrict_self`, the rights `LANDLOCK_ACCESS_*` and the structs of `linux_raw_sys::landlock`; `connect`, `sockaddr_in`. seccomp (`sys/seccomp.rs`): the one table of the audit arch of the build target (`AUDIT_ARCH_NATIVE`, `X32_SYSCALL_BIT`; `pod-hold` and `pod-confine` read it), `SockFilter`, `SockFprog`, the BPF opcodes, `bpf_stmt`, `bpf_jump`, the offsets of `seccomp_data` (`seccomp_arg_low` follows the byte order), `CLONE_FLAGS_ARG`, `seccomp_set_filter`. Each wrapper is one system call on a struct of the caller, so a child between its fork and its exec can call it |

A failure of `space` and `exec` is a `pod_core::Failure` at
`Stage::Host`: `Class::Usage` for a path with a NUL, `Class::Unavailable`
for no space or an unknown free space, the class of the I/O error
otherwise.

The crate reads no variable of the environment for its own work. The
caller gives the named directories of the write probe
(`writable::candidates`), and a function that tells which variables are
set (`interp::detect`). A probe child gets the environment of its parent
as it is. Three rows measure a variable, as a program of the host reads
it: `creat($HOME/.pod-hostprobe)` reads `HOME`, `getenv(HTTPS_PROXY)`
reads `https_proxy`, `HTTPS_PROXY`, `all_proxy` and `ALL_PROXY` (the order
of curl), and `getenv(SSL_CERT_FILE)+read` reads `SSL_CERT_FILE`.

## The rows of the host classes

The rows of the classes of podssh and podnet (T-714, T-715, T-745) are
census rows, each in its own probe child. None sends a packet past the
loopback. A row of a fact gives `ok` with items `KEY VALUE` in its reason
(`Outcome::value` reads one). A reason holds no path of the user, no host
of a proxy and no credential.

| Row | What it reads | The items or the denial |
| --- | --- | --- |
| `bind(127.0.0.1:0)` | a TCP bind alone | the errno of `bind` |
| `listen after bind(127.0.0.1:0)` | `listen(2)` after the bind | the errno of `listen`; a skip where the bind fails |
| `socket(AF_INET, SOCK_DGRAM)+connect`, `socket(AF_INET6, SOCK_DGRAM)+connect` | a UDP socket and its connect to the loopback (no packet) | the errno of the step that failed (`EAFNOSUPPORT` with no IPv6) |
| `socket(AF_INET, SOCK_RAW)`, `socket(AF_PACKET, SOCK_RAW)` | a raw ICMP socket and a packet socket of protocol 0 | the errno |
| `connect(127.0.0.1:1)` | a TCP connect that waits at most 2 s | `ok` with `ECONNREFUSED` in the reason (the loopback answers); `ENETUNREACH` or `EACCES`; a skip with no answer |
| `stat(/dev/pts)` | the path | the kind and the mode; `ENOENT` |
| `readlink(/proc/self/exe)` | in the probe process (`Kind::Here`): a host with no `/proc` starts no child | `ENOENT` |
| `tty_nr of /proc/self/stat` | the controlling terminal of the probe | `tty_nr N` |
| `open(/dev/tty, O_NONBLOCK)+poll` | an open with no wait and a poll with no wait: no byte is read | `read waits` or `read ready`; `ENXIO` with no controlling terminal |
| `line of getuid() in /etc/passwd`, `line of getgid() in /etc/group` | the lines whose third field is the id | `uid N; lines K` (`file absent` where there is no file) |
| `creat($HOME/.pod-hostprobe)` | `statfs` of `HOME`, then a new file in it, removed | `noexec 1` or `0`; the errno of the file; a skip with no `HOME` |
| `mount(proc) in NEWUSER+NEWPID`, `mount(proc) in NEWUSER+NEWNS`, `bind(/proc) in NEWUSER+NEWNS` | in a child: the user namespace and its maps, a mount namespace, `/` private, a tmpfs on `/tmp` with a directory, then the mount of the namespace rung (`pod-enter`): a fresh proc (in a PID namespace of the child, or with none) or the bind of the host's `/proc` and its remount; no mount reaches the host | `ok`; `denied` with the errno and the call in the reason (`EPERM`, `EACCES`); a skip with the errno where a step before the mount failed |
| `netns wire` | in a child: a user namespace and its maps, a network namespace, then the wire as `pod-hold` tries it with `WireChoice::Auto`: a TUN (`/dev/net/tun` and `TUNSETIFF`), else one veth pair (`RTM_NEWLINK`). The devices go with the namespace | `ok` with `wire tun`, or `wire veth; tun ERRNO` where the TUN failed; `denied` with `wire none; tun ERRNO; veth ERRNO` and the errno of the veth pair; a skip where a namespace was not made |
| `subid(caller)`, `subid(root)` | the line of the uid (and of its name; `root` for uid 0) in `/etc/subuid` and `/etc/subgid`: files only, no child makes a namespace | `uid N; subuid S:C; subgid S:C; usable 1`; each file gives `S:C` or `missing`, `unreadable`, `bad line`, `no line`; `usable 0` where one file gives no range |
| `newuidmap`, `newgidmap` | the first executable file of the name on `PATH`: its mode, its owner and its attribute `security.capability` | `state present+setuid`, `present+caps`, `present` or `missing` |
| `statfs(/etc/ssl)` | the mount flags | `rdonly 1; noexec 0` |
| `getenv(HTTPS_PROXY)` | the first variable of a proxy that is set | `set 0`, or `set 1; variable V; scheme S; credential 0; port P` |
| `getenv(SSL_CERT_FILE)+read` | the certificate file | `set 0`, or `set 1; certificates N`; the errno of the read |
| `read(/etc/resolv.conf)` | the `nameserver` lines; with none, a TCP connect to `127.0.0.1:53` | `nameservers N`, with `127.0.0.1:53 refused`, `answers`, `silent` or the errno |
| `read(/proc/net/route)`, `read(/proc/net/ipv6_route)` | a default route that is up (no reject route) in the main table | `default 1` or `0`; `ipv6 absent` where the kernel has no IPv6 |
| `prctl(PR_SET_SYSCALL_USER_DISPATCH)` (`probes::DISPATCH`, PodUtils/podvm#731) | the value of `/proc/sys/kernel/syscall_user_dispatch`, then an arm of Syscall User Dispatch in the child (an exempt range of the code of the row, a selector that lets each call through), then its disarm; a fork and an exec reset dispatch, so no other process is armed | `sysctl 0`, `sysctl 1` or `sysctl absent` (`unreadable`, `unparsed`; `dispatch::sysctl_word`) with `ok`, or with the errno of the arm (`EPERM`: the sysctl is 0); a skip with `EINVAL` where the kernel has no dispatch (before Linux 5.11, or no generic entry); `disarm ERRNO` where the disarm failed |


### The rows that send a packet out

The rows of `probes::NETWORK_ROWS` (`Kind::Network`) send a packet past
the host. With no `Settings::network` (the default), each is a skip that
names the setting, and no child runs. The spawner gives the targets
(`Network`: a name and its port, another name, a closed port, an IP
literal, a time limit) to the child in `POD_HOSTPROBE_NETWORK`, and drops
that variable of the caller. A reason holds no name of a target, no host
of a proxy, no credential and no byte of a body.

| Row | What it does | The items |
| --- | --- | --- |
| `CONNECT(HTTPS_PROXY, name)`, `... with no credential`, `CONNECT(HTTPS_PROXY, other)`, `CONNECT(HTTPS_PROXY, literal)` | a `CONNECT` through the proxy of the host; the head of the answer alone | `status N`, or `status none; end WORD` |
| `CONNECT(HTTPS_PROXY, name:closed port)` | the same to the closed port; after a 200, an SSH banner and one read of at most 1 s | `status 200; bytes 0` or `1` |
| `TLS(name)`, `TLS(other)`, `TLS(literal) with no name` | a ClientHello of TLS 1.2, through the proxy where a variable names one, else direct; the certificates of the server, with no check of a signature | `path proxy` or `direct`; `hello 1; certs N; issuer file; ca K` (the certificate of `SSL_CERT_FILE` that issued the chain), `issuer other` or `issuer none`; else `hello 0; end WORD` |
| `getaddrinfo(name)` | a lookup by the C library, in a thread with the time limit | `resolved 1; addresses N`, `resolved 0`, or `resolved 0; end silent` |

## The report

The feature `report` (serde and serde_json) gives the module `report`.
`report::write` gives one line of JSON with no newline at the end: an
object of the findings and the selection of one run. `report::read` gives
them back, and `write`, then `read`, then `write` gives the same text.
`read` accepts the keys in each order and each white space. A caller that
writes a document of its own puts the object under one key and reads that
key back with `read`, so the caller keeps one writer.

The object holds what the run measured. It holds no constant of the crate
and no value that another field gives: the name of an errno
(`Errno::name`), the group of a row (`probes::find`), the requirement of a
rejected rung (`Rung::requirement`), what a rung must never claim.

| Field | Type | What |
| --- | --- | --- |
| `schema` | number | the version of the object, `report::SCHEMA` (1); the first key |
| `findings.rows[]` | object | one for each row of `Findings::rows`, in its order |
| `findings.rows[].name` | string | the name of a row of `probes::PROBES` |
| `findings.rows[].verdict` | string | `ok`, `denied` or `skip` (`Verdict::word`) |
| `findings.rows[].errno` | number or null | the errno; never null for `denied` |
| `findings.rows[].reason` | string | the reason; empty for none |
| `findings.identity` | object | `Identity`: `uid`, `gid` (numbers), `groups` (numbers), `uid_map`, `gid_map`, `setgroups`, `cap_eff`, `cap_prm`, `cap_bnd`, `seccomp`, `seccomp_filters`, `no_new_privs`, `threads` (string or null), `unreadable` (strings) |
| `findings.writable[]` | object | one for each write probe: `path`, `source`, `verdict`, `errno`, `reason` (as a row), `space` (null, or `blocks_free`, `block_size`, `inodes_free`), `space_errno` (number or null) |
| `findings.self_exe` | string | the path from which the probe children started |
| `selection.rung` | string | the rung (`Rung::word`) |
| `selection.rejected[]` | object | one for each rejected rung: `rung`, `evidence` |
| `selection.controls_answered` | boolean | each control answered |
| `selection.control_notes` | strings | the notes of the controls |
| `selection.isolation` | object | what the host can open at `selection.rung` (`isolation::Isolation`): `user` (`none`, `identity`, `range`), `pid` (boolean), `proc` (`fresh`, `bound`, `none`), `net` (`shared`, `private`). It is the one answer that the rows give: a consumer in another language reads it and derives nothing. Optional: `read` derives it from the rows when it is absent |

`read` refuses, with a `ReadError`: a text that is not a JSON object, or
an object with a missing or an unknown field (`Form`); a `schema` that is
absent, not a number or not `SCHEMA` (`Version`, before the form); a row
name that `probes::PROBES` does not name (`UnknownRow`) or that comes two
times (`DuplicateRow`); a verdict or a rung that is not a word of the
crate (`Word`); a `denied` with no errno (`DenialWithoutErrno`). Each row
name of the result is the `&'static str` of its entry of `PROBES`. A
change of the form of the object changes `SCHEMA`.

The JSON Schema (2020-12) of the object is
`schemas/hostprobe-report.v1.schema.json` of the repository, released
with each tag. The feature `schema` (the feature `report` and schemars)
gives `report::schema()`, the same schema as a `serde_json::Value`, and
`report::SCHEMA_ID`, its `$id`: a consumer validates a report against it
with no copy of the file. The schema comes from the wire types: `schema`
is the constant `SCHEMA`, a verdict, a rung and the name of a row are an
`enum` of the words of the crate, a `denied` row or write probe needs an
integer `errno`, and an object has no other field. Only a row name that
comes two times passes the schema and fails `read`. A test holds the file
to the types: after a change of a wire type, write it again with
`POD_HOSTPROBE_WRITE_SCHEMAS=1 cargo test -p pod-hostprobe --all-features
schema`. `tests/examples/report/` has three valid reports (`valid-host-classes.json` holds each row of the host classes) and ten invalid
ones; `tests/examples/expect.json` gives the reason of each, and each
example gets the same verdict from `read` and from a validator of JSON
Schema (boon).

## Parity

Against podvm `crates/podvm-probe`, `crates/podvm-image/src/space.rs` and
`crates/podvm-image/src/exec_probe.rs` at `2c03085`:

| Capability of podvm | Here |
| --- | --- |
| [x] One disposable child for each probe, the line and the exit status cross-checked | `child` |
| [x] The three states, the wire line | `verdict` (magic `pod-hostprobe/1`) |
| [x] The probe table and the bodies (66 rows; 67 with the leg `USERNS_LEG` of T-670) | `probes`, with the rows of T-744, T-714, T-715, T-745 and T-866, T-2998, T-3457, T-3461 and T-3460 (109 rows) |
| [x] The selection of the rung, `Strictness`, the controls, `Provides` | `select` |
| [x] `BANNER_ROWS`, `banner_cell` | stay in podvm, with its report |
| [x] Create, configure, attach and use of a mount | `mounts` |
| [x] The machine legs and profiles | `machine` |
| [x] The supervise and supervision legs | `supervise` |
| [x] The ID maps and the cache key | `identity` (the interpreter is a parameter) |
| [x] The emulator check | `interp` (the environment is a parameter) |
| [x] `binfmt_misc` | `binfmt` |
| [x] The write probe | `writable` (the candidates are a parameter) |
| [x] The raw system calls, the trap of powerpc64 and s390x, the shed of fds after a fork | `sys` |
| [x] Blocks, inodes, the file-size ceiling, the choice of a destination | `space` |
| [x] The exec probe of a directory | `exec` (also tries `ETXTBSY` again, within a bound) |
| [x] `exit`, `json`, `report`, `nongoals` | stay in podvm: its CLI and its report; podvm's report embeds the object of `report` (feature `report`) |
| [x] The tests: 90 unit tests (all of the moved files but `the_banner_cell_names_the_errno_rather_than_the_word_denied`), 10 integration tests | yes, with their names; 2 new unit tests; `tests/children.rs` runs the rows |

## Adoption map (podvm)

| Old path | New path |
| --- | --- |
| `podvm_probe::sys::*` | `pod_hostprobe::sys::*` |
| `podvm_probe::{Findings, run, run_child}` | `pod_hostprobe::{Findings, run, run_child}`: `run(&settings, &writable::candidates(&named))`; `run_child(name, &mut stdout)` writes the line (a name that is not a probe gives a skip line and 2; podvm printed `podvm: no probe named` on stderr) |
| `podvm_probe::CHILD_FLAG` | `pod_hostprobe::Settings::child_flag`, podvm's value `--probe-child` |
| the `argv[0]` `podvm` of a probe child | `Settings::child_name`, podvm's value `podvm` |
| `$PODVM_STORE` in the messages of `space` and `exec_probe` | `Settings::directory_setting`, podvm's value `Some("$PODVM_STORE")` |
| `podvm_probe::verdict::*` | `pod_hostprobe::verdict::*` (`WIRE_MAGIC` is `pod-hostprobe/1`) |
| `podvm_probe::select::{Rung, Selection, Strictness, Provides, Rejection, control_rows}` | `pod_hostprobe::select::*` |
| `podvm_probe::select::{BANNER_ROWS, banner_cell}` | podvm, with `report` |
| `podvm_probe::probes::*` | `pod_hostprobe::probes::*` |
| `podvm_probe::identity::confinement_key(&id)` | `pod_hostprobe::identity::confinement_key(&id, &interp::detect(&is_set))` |
| `podvm_probe::interp::detect()` | `pod_hostprobe::interp::detect(&\|v\| std::env::var_os(v).is_some())` |
| `podvm_probe::writable::probe()` | `pod_hostprobe::writable::probe(&writable::candidates(&named))`; podvm reads `PODVM_STORE` and then `writable::VARIABLES`, and gives each set value as `(value, "$NAME")` |
| `podvm_probe::{binfmt, machine, mounts, supervise, child, identity}` | `pod_hostprobe::{binfmt, machine, mounts, supervise, child, identity}` (`child::Spawner::new(&settings)`) |
| `podvm_probe::{exit, report, nongoals, json}` | stay in podvm |
| the findings and the selection in podvm's `report::document`, read back by the probe cache | `pod_hostprobe::report::write` under one key of the document, and `report::read` of that key (feature `report`) |
| `podvm::incus::usage::{cpu_usec_v2, cpu_usec_v1, bytes}` | `pod_hostprobe::usage::{cpu_usec_v2, cpu_usec_v1, bytes}` |
| `podvm::incus::usage::Meter` (`open`, `read`) and the cgroup part of `Measure` | `pod_hostprobe::usage::{Meter, Usage}`: podvm keeps its mount at `/.podvm/.meter`; in the mount of `cgroup2` it calls `Meter::v2(MOUNT)`, on a failure `Meter::default()` with `note(failure.chain())`, then `v1_memory(MOUNT)` and `v1_cpu(MOUNT)` in the mounts of `memory` and `cpuacct`. `read()` gives `Usage` (`cpu_usec`, `peak_bytes`, `oom_kills`, `why`); `Measure`, its JSON, `seal`, `Anchor` and `end_tree` stay in podvm. The sign of the memory controller is `memory.events`, not `memory.peak`: a kernel 5.8 to 5.18 stays on cgroup2 with a peak of `None` and its reason |
| `podvm::incus::usage::mounts` (the cgroup mounts of mountinfo, at `88e1a0d`) | `pod_hostprobe::usage::Mounts`: where the mount at `/.podvm/.meter` fails (EACCES of AppArmor), podvm opens the meter with `Mounts::of_host()?.meter()`; a caller that keeps the run can give a failure of `of_host` to `note` of `Meter::default()`. `incus::usage::better` (of two meters, the one that reads more values) stays in podvm |
| `podvm_probe::kvm::{Backend, backend, backend_at, grade, says}` (at `068db24`) | `pod_hostprobe::kvm::*` (`says` names "the probe", not podvm) |
| `podvm_probe::pvm_host::{Route, route_of, tree, line, REFUSAL, KERNEL_VAR, MODULES_VAR, route}` (at `068db24`) | `pod_hostprobe::pvm::{Route, route_of, tree, line, refusal, Names}`: podvm keeps `KERNEL_VAR` and `MODULES_VAR`, makes `Names { kernel: KERNEL_VAR, modules: MODULES_VAR }`, and its `route()` is `route_of(NAMES, std::env::var_os(KERNEL_VAR), std::env::var_os(MODULES_VAR))`; `REFUSAL` is `refusal(NAMES)`, and `line(&r)` is `line(NAMES, &r)` |
| `podvm_probe::leaf::*` (at `068db24`) | `pod_hostprobe::cgroup::leaf::*` (the same items; a line says "a run makes no leaf there", not "podvm"). The test of the key `cgroup` of podvm's report (`the_cgroup_key_has_the_leaf_or_the_why`) stays in podvm |
| `podvm_supervise::report::{oom_kills_in, oom_kills_of}` | `pod_hostprobe::usage::{oom_kills_in, oom_kills_of}` |
| `podvm_image::space::{read, require, choose, mib, dir_bytes, file_ceiling, Have, Free, Candidate}` | `pod_hostprobe::space::*`; `require(&settings, ...)`; the error is a `pod_core::Failure`, which podvm maps to its `Error::NoSpace` (`Class::Unavailable`) and `Error::Store` (`Class::Usage`) |
| `podvm_image::exec_probe::{probe_store_exec, try_exec, ExecProbe, ExecVerdict}` | `pod_hostprobe::exec::{probe_dir_exec, try_exec, ExecProbe, ExecVerdict}`; `probe_dir_exec(&settings, dir)` |
| the gate paths of `crates/podvm-gate` (`podvm-probe` tests, `namespace`, `namespace_base`) | the adoption patch changes them |

A row that makes a node or a file makes it in a new private directory
`pod-hostprobe-RANDOM` (mode 0700) of `Settings::scratch`, never in the base
itself. Two runs at once do not share a name, and the probe removes the
directory on each path out, also a panic. An unlink that fails is a note in
the row ("PATH stays: unlink failed with ERRNO"), and the directory is renamed
`pod-hostprobe-stale-RANDOM`. The next row of the same user gives a skip that
names it and makes no new node.

## Tests

`cargo test -p pod-hostprobe`. A test that needs a user and a mount
namespace starts with `pod_testkit::need_userns!()`, and a test that runs
`/bin/sh` with `pod_testkit::need_tool!("/bin/sh")`: on a host that lacks
it, the test skips with a line `skipping, REASON`. `tests/children.rs`
has no libtest: it reads the child flag first and runs the whole set in a
private mount namespace where it can get one. No test under libtest runs
the probes: a child of a libtest binary refuses the child flag. With the
feature `report`, `tests/children.rs` also writes the report of this host,
reads it back, and compares the rows, the rung and the text; the plant
`hostprobe-t625-rung-not-read-back` proves it.

The unit tests of `usage` hold the parsers in tables (a count, a missing
line, a value that is not a count, the nanoseconds of `cpuacct.usage`
rounded down to microseconds) and read made-up cgroup trees in the
temporary directory:
`usage::tests::cgroup2_with_no_memory_controller_gives_way_to_v1` (a
host with both versions), `cgroup2_with_its_memory_controller_serves`,
`cgroup2_with_no_memory_peak_stays_on_cgroup2` (Linux 5.8 to 5.18),
`each_missing_value_gives_its_reason`, and
`a_meter_reads_its_open_files_again_from_the_start` (a read after the
remove of the directory).

The tests of `usage::Mounts` hold the cases of PodUtils/podvm#659 in one
table, `usage::mounts::tests::the_cgroup_directories_come_from_mountinfo`
(a hosted runner, a hybrid host, a sub-tree, an item that only starts with
`memory`, the escapes, a bad and a cut escape, a relative path, no
separator, too few fields, another file system, the last line, an empty
text, a line over the bound). `a_mount_point_that_fails_the_check_does_not_count`
gives a check that answers a tmpfs or a failed `statfs`, and the plant
`hostprobe-mounts-point-check-ignored` proves it.
`the_mounts_of_the_host_pass_their_check` runs `Mounts::of_host` on this
host and checks each directory with `statfs(2)`.

The tests of `kvm`, `pvm` and `cgroup::leaf` read made-up trees in the
temporary directory: `kvm::tests::the_backend_of_dev_kvm_follows_the_loaded_modules`
(a table of `/sys/module`: PVM with a hardware module is PVM, no module is
`Unknown`), `pvm::tests::the_route_takes_one_release_and_refuses_the_rest`
(each shape of the modules directory and each incomplete route), and
`cgroup::leaf::tests::the_leaf_or_the_why_follows_the_host` (one row for
each `Why`), `the_probe_names_the_controllers_that_a_leaf_gets`,
`the_dry_enable_writes_nothing`, `each_why_has_one_word` and
`the_probe_of_this_host_gives_a_leaf_or_one_line`. No test needs
`/dev/kvm`.

`exec::tests::the_flag_of_the_mount_decides_the_remedy` checks the
sentence of each value of the `noexec` flag, and the plant
`hostprobe-exec-always-names-the-filesystem` proves it.
`the_noexec_flag_agrees_with_the_mount_table` checks the flag against
`/proc/self/mounts`, and `a_noexec_mount_is_named_by_the_probe` (root)
probes a `noexec` tmpfs.
`tests/host_rows.rs` (no libtest) runs each row of the host classes
against what the test reads itself (the terminal, the lines of the ids,
the mount of `HOME`, the variables of a proxy and of the certificate file,
the resolver), and as root again as uid 65534, where a raw socket gives
`EPERM` and a file in a `HOME` of root gives `EACCES`;
`scripts/ci/userns-tests.sh` runs it too. The unit tests of
`probes/files.rs` and `probes/network/tests.rs` hold the parsers (the
field `tty_nr`, the lines of an id, the items of a proxy URL with no host
and no credential, the `nameserver` lines, the default routes). The plants
`hostprobe-listen-row-measures-the-bind`, `hostprobe-connect-reset-denied`,
`hostprobe-tty-nr-field-shifted`, `hostprobe-proxy-host-in-reason`,
`hostprobe-route-reject-default` and `hostprobe-proc-row-in-a-child`
prove them.
`machine::tests::the_legs_of_a_refusal_are_separated_where_a_reason_ends`
and `supervise::tests::the_refusal_names_every_missing_leg_in_run_order`
check that `; ` separates the legs of a refusal and that the verdict comes
one time; the plants `hostprobe-machine-legs-run-together` and
`hostprobe-supervise-legs-run-together` prove them.
The unit tests of `net/listen/tests.rs` hold the parser of the listening
sockets (real files of both families, the byte order of a big-endian
host, a truncated line, a field with a sign, a file over the bound of the
rows and over the bound of the bytes), the owner by a fake `/proc`, the
reason of a root with no `/proc`, and a listener of the test itself (its
port, its inode and its process id); the plants
`hostprobe-listen-table-keeps-each-state` and
`hostprobe-listen-bound-not-flagged` prove them.
The unit tests of `net/tests.rs` hold the parsers of `net` (the
resolver with comments, zones and malformed lines, the routes of IPv4 and
IPv6 of a cloud VM, the DMI words of each cloud); the plants
`hostprobe-t2043-connected-keeps-local`, `hostprobe-t2043-zone-on-ipv4`,
`hostprobe-t2043-mask-with-hole` and `hostprobe-t2043-hyperv-is-azure`
prove them.
`select::tests::the_leg_through_a_user_namespace_selects_namespace`
checks the selection through the leg, and the plant
`hostprobe-userns-leg-not-selected` proves it. `tests/userns_leg.rs` (no
libtest) runs the leg as a caller with no capabilities (as root, the
binary starts again as uid 65534); `scripts/ci/userns-tests.sh` runs it in
CI and fails on a skip, and the plant `hostprobe-userns-leg-no-user`
proves it.
`sys::tests::the_kernel_mask_has_the_kernels_size_and_keeps_signals_1_to_64`
checks the size of the mask against `_NSIG`, the order of signals 1 to
64 through the words of the kernel, and a `signalfd` with the mask; the
plants `hostprobe-t618-mask-not-the-kernels-size` and
`hostprobe-t618-mask-words-out-of-order` prove it.
`sys::tests::the_creation_flags_and_the_errno_numbers_are_the_kernels`
makes the kernel refuse a create with `O_CREAT | O_EXCL`, empty a file
with `O_TRUNC`, and refuse a name of 300 bytes, and compares each errno
with the constant; the plants `hostprobe-t619-o-excl-of-another-target`
and `hostprobe-t619-errno-of-another-target` prove it.

## Sources

`SOURCES` lists each imported file of podvm with its blob, and the
`check-sources.py` check compares them with podvm's `main`. The files of
podvm that stayed (`exit.rs`, `json.rs`, `report.rs`, `report/`,
`nongoals.rs`) are `skip` lines. The second block of podvm names the files of the
reader of the usage of a cgroup (`usage`), of which a part came. The third
block names `kvm.rs`, `pvm_host.rs` and `leaf.rs` of `podvm-probe`, which
the first block skips.
