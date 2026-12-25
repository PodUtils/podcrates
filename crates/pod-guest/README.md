# pod-guest

A disposable QEMU guest on Linux. One emulator child, a per-run qcow2
overlay over a read-only base image, and a FAT16 mailbox volume that the
host and the guest both see. There is no daemon and no libvirt. Four
rules:

1. The accelerator comes from the machine profile of `pod-hostprobe`:
   `kvm` where the `full` profile holds, `tcg` where only `tcg` holds, and
   a refusal where neither holds. TCG is slower; it is not a refusal.
2. The base image is never written. A run writes to an overlay; a
   provision converts the overlay into a new standalone image with no
   backing file.
3. The mailbox is the channel of a run. By default the guest has no
   network (`-nic none`); `Plan::options` can give it one ("The options of
   a plan"). The host writes the command and a random token before the
   boot, and reads the exit code, stdout and stderr after the guest stops.
   A result with another token is refused.
4. A run that times out is stopped and reported, never `Ok`. The stop says
   if the emulator was reaped (`Stop::Confirmed`) or only signalled
   (`Stop::Attempted`). The text says what the mailbox tells of the agent;
   with `Settings::evidence`, the run keeps a screen taken before the stop,
   the serial log, the error stream of the emulator and the mailbox, and
   the text names their directory.

Two flavours share the mailbox, the token, QMP, the per-run directory and
the stop:

* UEFI: q35, OVMF (code read-only, a copy of the variable store for each
  run), two NVMe disks (the overlay; the mailbox with
  `cache=writethrough`), or the mailbox on a USB stick with a removable
  medium (`MailboxBus::Usb`). A `cmd.exe` agent, which a provision boot installs
  as an `onstart` scheduled task, writes `WQREADY.TXT` when it finds the
  mailbox, runs the command in a child `cmd /c` (stdin `NUL`; an `exit` in
  the command ends the child, not the agent), writes the result and powers
  the guest off. It tries the shutdown again each second until Windows
  takes it (300 tries), waits about one second between two probes also
  where `ping` does not wait, and appends each step to `WQLOG.TXT`. With `WQKEEP.TXT` on the mailbox (`Mode::KeepAlive`) the
  agent keeps the guest up and polls for the next token; a last command
  with no `WQKEEP.TXT` powers the guest off. Each next command comes on a
  new mailbox medium through QMP ("The next command", below).
* DOS: FreeDOS 1.4 on `pc` with SeaBIOS and two IDE disks. The crate types
  the boot keys and two lines into the console through QMP and polls the
  mailbox for the result.

The crate also gives a guest kernel its modules: it reads the squashfs
modloop of the kernel on the host and returns the modules that the guest
needs, with their dependencies ("The modloop", below). It writes an
empty ext4 file system into a sparse file for a writable disk of a guest,
with no `mke2fs` on the host ("The ext4 disk", below).

The crate is Linux only (`#![cfg(target_os = "linux")]`): on another
target it is empty. It reads no variable of the environment and prints
nothing. At run time it starts the emulator and `qemu-img` that the caller
names. No test needs KVM or QEMU; the five tests that start a real
emulator skip where no `qemu-system-x86_64` is on `PATH` (the KVM one also
where `/dev/kvm` does not open; the two of the warm start and the one of
the swap also where no `qemu-img` is on `PATH`).

A guest of the UEFI flavour in keep-alive mode can be saved once and
restored at each later run in place of a boot ("The warm start", below).

## API

| Item | What |
| --- | --- |
| `Settings` | `scratch_root` (the directory of the per-run directories), `scratch_prefix`, `keep` (keep each per-run directory), `marker` (the content of `WQMARK.TXT`), `oem` (the OEM name of the volume, 8 characters at most), `evidence` (the directory where a run that times out keeps its evidence; `None`: none). `Settings::new(root)` gives `pod-guest-`, no keep, `pod-guest`, `PODGUEST`, no evidence |
| `Plan`, `Accel`, `accel_for(Option<Profile>)` | the description of one run (emulator, accelerator, firmware, overlay, mailbox, serial log, QMP socket, memory, CPUs, more arguments); `Accel::{word, line, cpu}` (`kvm`/`host`, `tcg`/`max`) |
| `Options` (`plan::options`): `nic` (`Nic::None` by default, `Nic::User(UserNet { model, forwards, restrict })`), `virtio`, `media` (`Medium { kind, path, readonly, boot }`), `vnc`, `usb_tablet`, `serial_socket`, `channels` (`Channel { name, socket }`), `hyperv`, `mailbox` (`MailboxBus::{Nvme, Usb}`, `Nvme` by default); `check()`; `MAILBOX_DRIVE` (`mbox`, the drive), `MAILBOX_ID` (`wqmbox`, the device of a USB mailbox: the `id` of QMP), `MAILBOX_USB` (`wqmboxusb`, its USB transport); `Forward::{local, spec}`, `Proto`, `NicModel`, `Virtio`, `MediumKind`, `escape`, `QGA_CHANNEL`, `HYPERV_FLAGS`, `MAX_SOCKET_PATH`, `MAX_CDROMS` | the options of a full guest of the UEFI flavour ("The options of a plan") |
| `argv(&plan)`, `overlay_argv`, `convert_argv`, `plan::base_format` | the UEFI machine line with no program; `qemu-img create -f qcow2 -F FMT -b BASE`; `qemu-img convert -f qcow2 -O qcow2 OVERLAY OUT` (a new image with no backing file; `qemu-img commit` has no output file, PodUtils/podvm#277) |
| `Request`, `Mode`, `Outcome`, `mailbox(&s, agent, &request)`, `outcome(&fat16, token)`, `poll_outcome(&fat16, token)`, `next_command(&mut fat16, &request)` | the command, the token, the limit and the mode (`Once` by default; `KeepAlive` puts `WQKEEP.TXT` on the mailbox); the code, the token and the streams; the mailbox of a run; the result of a mailbox after the power-off (`None`: the guest wrote no result; another token is `Protocol`); the result of a mailbox of a guest that runs (`None` also for another token or a code that does not parse: the guest writes it at the time); the next command on a mailbox that no running guest has mounted (the result before goes, then the command and the token; `Once` removes `WQKEEP.TXT`) |
| `stage(&s, qemu_img, base, &plan, agent, &request)`, `run(&s, &plan, &request)`, `stop(&plan)` | the mailbox file and the overlay; the boot to the power-off and the result, with the error stream of the emulator in the per-run directory (a `KeepAlive` request is `Usage`: its guest does not power off); QMP `quit` |
| `provision(&s, qemu_img, base, &plan, out, &ready, wait)` | one boot that waits for a ready guest (`ready::Ready::screen(deadline)`: a screen that settles; or `Sign::After(time)`: a fixed time after the spawn), types the installer into the console, waits up to `wait` for the power-off, then the convert into `out`; returns `SETUP.TXT`. No ready guest is a failure with the cause `ready::Unready`. Each failure after the spawn stops the emulator, also a refusal of the keys by QMP |
| `rdp` | `ready(addr, deadline)`: a TCP connect, `REQUEST` (TPKT, an X.224 Connection Request and an RDP Negotiation Request for TLS and CredSSP), and one TPKT of at most `MAX_REPLY` (64) bytes, each step before the deadline; `Answer::{Ready(Protocol), Refused(code)}` (`Protocol::{Standard, Tls, CredSsp, RdsTls, Other(u32)}`; `Refused`: a Negotiation Failure), or `Error { step, detail }` with `Step::{Connect, Write, Read, Parse, Time}`; `parse(&reply)`. A TCP accept alone is no sign: the forward of the emulator accepts while the guest boots. No credential |
| `ready` | `wait(&plan, &mut child, &Ready { signs, deadline, every })` (the index of the first sign that holds), `Sign::{Marker, Serial(text), Screen { settle }, After(time)}`, `Ready::screen`, `Unready::{Deadline { after, signs }, Exited { status }}` (`Timeout`, `Unavailable`), `unready(&failure)`, `Scan` (a text in a file that grows), `SETTLE`, `EVERY`, `CURSOR` (the box of a change that is no change, 32x32 pixels) ("The readiness") |
| `scratch_dir(&s, tag)`, `scratch_of(&plan)`, `cleanup(&s, &plan)`, `RunGuard::arm(&s, &plan)` | a new per-run directory `PREFIX` + `TAG-RANDOM` (16 hex digits, `pod_core::files::new_temp_dir`; a directory that is there is never taken), mode 0700; the directory of the mailbox; its removal (only a directory with the prefix, not with `keep`); the removal on drop |
| `Stop`, `Timeout { after, stop }` (`failure`, `failure_with(more)`), `timeout_of(&failure)` | the end of a stopped emulator; the cause of a run at its limit |
| `evidence` | `dir(root, token)` (`ROOT/timeout-TOKEN`, each character of the token that is not a letter, a digit, `-` or `_` as `_`), `seen(&fat16, token)` (what the mailbox tells of the agent: no `WQREADY.TXT`, no result, or a result and no power-off; then the last 8 lines of `WQLOG.TXT`), the file names `SCREEN`, `SERIAL`, `EMULATOR`, `MAILBOX`. A run that times out takes the screen through QMP before the stop and copies the files after it |
| `emulator` | `run_steps(argv)` (a tool to its end; a failure names the program and its stderr), `spawn_emulator(&plan, args, stderr)` (a process group of its own), `stop_emulator`, `stop_with` (QMP `quit`, `SIGKILL` to the group, a bounded reap), `QUIT_WAIT`, `STOP_WAIT`. Inside the crate, `Running` holds a spawned emulator and stops it when it is dropped, so that `provision`, `run` and the warm restore leave no emulator after an early failure |
| `agent` | the file names of the protocol (`MARKER`, `GO`, `CMD`, `OUT`, `ERR`, `CODE`, `SETUP`, `READY`, `KEEP`, `LOG`, `AGENT_NAME`, `SETUP_NAME`, `AGENT`), `READY_TEXT`, `Mode`, `ready(&fat16)` (the agent wrote `WQREADY.TXT`), `AGENT_CMD`, `SETUP_CMD`, `command_file`, `command_from_argv`, `quote`, `Code`, `parse_code`, `nonce()`, `nonce_from(&mut Entropy)` |
| `dos` | `argv`, `stage(&s, ...)`, `run(&plan, batch, token, timeout)`, `batch_from_argv`, `DEFAULT_MEM_MIB`, `CPUS`, `DEFAULT_TIMEOUT_SECS`, the boot waits `TO_MENU_MS`, `TO_PROCEED_MS`, `TO_PROMPT_MS`, `MBOX_DRIVE`, `BAT` |
| `fat16` | `Fat16` (`new`, `with_oem`, `from_image`, `put` (an 8.3 name, or a long name of up to `MAX_LONG_NAME` = 32 characters with VFAT entries and an alias `BASIS~N.EXT`), `get` (by the 8.3 name, the alias or the long name, in any case), `remove` (the file, its clusters and the long-name entries before it; `Ok(false)`: no such file), `list` (the long name where there is one), `is_mailbox`, `image`, `volume_id`, `set_volume_id`), `checksum` (of an 8.3 alias, for its long-name entries), `format`, `format_with`, `oem_bytes`, the geometry (16 MiB behind an MBR at LBA 2048, 4 KiB clusters), `LABEL`, `OEM`, `VOLUME_ID` |
| `fetch` | `Ceiling { max_bytes, fsize }` (the ceiling of one entry), `check_declared`, `Origin` (`get(from) -> Reply`: the caller's HTTP client; `from > 0` sends `Range: bytes=FROM-`), `Reply { status, length, range, body }`, `Stream::new(reader, declared)` (an origin of one stream that does not resume), `store(&mut origin, dest, want, ceiling, tries)` (the sha256 in hex; see "The store"), `partial` (`NAME.part`), `Span`, `parse_content_range` (of `pod_core::http1`), `Refusal` (`DeclaredTooLarge`, `OverCeiling`, `Digest`, `Size`, `Range`, `Status`, `Broken`, `Busy`; `keeps_part`), `refusal(&failure)` |
| `qmp` | `Monitor` (`connect(path, wait)` (each try a connect with `O_NONBLOCK` that never waits in the kernel, tried again up to `wait`; the failure names a full queue of the monitor, a socket that never appeared, or a socket with no listener; the greeting has the bound `ANSWER_WAIT`; QEMU serves one client at a time, so a caller drops its connection before it opens a new one), `call`, `ask(body)` (the response line, within the bound of one answer), `set_answer_wait(wait)`, `ask_within(body, wait)`, `late(wait)` (the late answer of the last request that had no answer in its bound), `owes`, `take_events` (each event read, at most `EVENTS_KEPT`), `keys`, `screendump(file)`, `quit`; each request has an `id` at its end, and an answer is matched by its `id`, or by the order of the requests where the monitor gives back no `id`), `ANSWER_WAIT` (5 s, the default bound of one answer), `EVENTS_KEPT`, `send_key`, `json_text`, `json_member(line, key)` (a string member of a response), `json_bool(line, key)` (a member `true` or `false`), `list_entries(line)` (each object of the list of a response, as text), `is_event`, `response_ok`, `key(char)` (the `send-key` name and shift for a US layout), `HOLD_MS` |
| `warm` | `fingerprint(&plan, base_digest, agent)` (`Fingerprint { qemu, cpu, firmware, base, agent, machine }`, `text()`), `qemu_version`, `host_cpu(cpuinfo)`, `machine_line(&plan)`, `stage_idle(&s, qemu_img, base, &plan, agent)`, `save(&plan, &fingerprint, dir, wait)`, `idle(&fat16)`, `restore(&s, qemu_img, &plan, agent, &request, &warm) -> (Child, Swap)`, `incoming_argv(&plan, dir)`, `start(&s, qemu_img, base, &plan, agent, &request, &warm) -> Started { child, how, swap }`, `Warm { dir, fingerprint, wait }`, `Start::{Warm, Cold(Cold)}`, `Cold::{Missing, Stale { saved, now }, Failed { why }}` (`NotFound`, `Config`, `Unavailable`), `cold(&failure)`, the file names `STATE`, `ROOT`, `MAILBOX`, `VARS`, `FINGERPRINT`, `FORMAT`, `Fingerprint::inputs()` ("The warm start") |
| `warm::line` | the saved state of any machine line, with no `Plan`: `freeze(&Freeze { monitor, stream, transport, fallback, wait }, &mut hooks) -> Frozen { stream, goes_on }`, the trait `Stopped` (`before`, `after`; `()` does nothing), `save(&Save { monitor, stream, record, fingerprint, notes, transport, fallback, unique, wait }, &mut hooks) -> SaveEnd { saved: Result<Saved { bytes, took, transport }>, goes_on }`, `Record { transport, bytes, notes, fingerprint }` (`text`, `parse`, `note`), `RECORD`, `check(stream, record, fingerprint) -> Record`, `first_difference`, `incoming(line, transport, stream)`, `running(monitor, Option<&mut Child>, wait)`, `Transport::{File, Pipe}` (`word`, `of`, `save_uri`, `load_uri`), `Inputs` (`new`, `with`, `emulator`, `file`, `digest`, `machine`, `entries`, `text`), `cpu(accel)` ("A saved state of any machine line") |
| `swap` | `Swap::new(&plan, token)` (`Usage` for a mailbox that is not `MailboxBus::Usb`), `Swap::restored(&plan)` (the idle mailbox of a warm restore: an empty token), `current()`, `token()`, `poll()` (the settled outcome of the current command; `None` with no command), `next(&mut monitor, &s, agent, &request)` (a new mailbox with the next volume id in the other file, then QMP `blockdev-change-medium` with `force`; `Usage` before a settled result or, after a restore, with no idle agent; `Protocol` for a refusal, and the medium stays); `settled(&fat16, token)` (the code of the token and no `WQGO.TXT`), `change_request(file)` (the device by `id`, not by the deprecated `device`; with `force`: the guest locks its medium), `mailbox_locked(query_block)` (the lock in the entry whose `qdev` is `wqmbox`), `mailbox_file(query_block)` (the file of its medium), `other_file(&plan)` (`MAILBOX.swap`) ("The next command") |
| `modloop` | `modules(reader, kernel_release, names) -> ModuleSet` (`release`, `modules`: each `Module { path, name, bytes }` in load order, `builtin`, `dep`, `size()`), `Fault`, `fault(&failure)`, `MAX_SET`, `RELEASE_DIRS`; the module tree: `closure(dep, builtin, config, &wants) -> Closure` (`load`: each `Load { name, path }` in load order, `builtin`, `missing`: each `Missing { name, by, symbol, config }`), `Tree::parse(dep, builtin, config)` with `closure`, `have(name) -> Have`, `config(symbol)`, `Want::need(name, by)`, `Want::optional(name, by)`, `Want::with_symbol`, `symbol(name)`, `read_module(path)`, `read_module_within(path, max)`, `decompress(name, raw, max)`, `MAX_MODULE`, `name_of(path)`, `SUFFIXES` ("The module tree"); the config of a kernel file: `kernel_config(bytes)`, `kernel_config_file(path)`, `Tree::from_config(text)`, `Tree::guest_drivers()`, `GUEST_DRIVERS`, `MAX_KERNEL`, `MAX_CONFIG` ("The config of a kernel file") |
| `ext4` | `write_empty(&file, bytes, &names)` (an empty file gets the length `bytes` and the metadata of an empty ext4 file system; the rest stays holes), `Names { uuid, hash_seed, label }` (`Names::random(label)`, `Names::from_entropy(&mut entropy, label)`: a version 4 UUID and a hash seed), `Layout::of(bytes)` (`blocks`, `groups`, `inodes_per_group`, `gdt_blocks`, `itable_blocks`, `free_blocks()`, `inodes()`, `group_start(g)`, `group_blocks(g)`, `overhead(g)`, `block_bitmap(g)`, `inode_table(g)`), `Layout::fit(data, inodes)`, `write_heads(&file, &layout, &names, &counts, now)` with `Counts { free_blocks, free_inodes, dirs }`, `bitmap(used, valid)`, `has_super(group)`, `BLOCK`, `BLOCKS_PER_GROUP`, `INODE_SIZE`, `FIRST_INO`, `ROOT_INO`, `MIN_BYTES`, `MAX_BYTES`, `LABEL_LEN` ("The ext4 disk") |
| `qcow2` | `write(&raw, &out) -> u64` (the bytes of the qcow2 file), `Disk::new(size, parts)` of `Part::Bytes(at, bytes)` and `Part::File(at, &file, len)`, `write_disk(&disk, &out) -> u64`, `Layout::of(size, data)` (`header()`, `tables()`, `data_offset(n)`, `total()`), `used_clusters(&raw, size)`, `CLUSTER`, `CLUSTER_BITS`, `L2_ENTRIES`, `REFS_PER_BLOCK`, `COPIED` ("The qcow2 file") |
| `ext4::tree`, `ext4::image` | `Tree::walk(rootfs, &meant)` with `Meant { owners, unset }` (`Meant::from_sidecar(text)`: from the sidecar of `pod-extract`), `Tree::put(path, kind, perm)`, `Tree { nodes }`, `Node { kind, perm, uid, gid, mtime, xattrs, links }`, `Kind::{Dir, Reg { src, size }, Link, Fifo, Chr, Blk}`, `Attr`, `of_image(name)`; `image::plan(&tree)`, `image::plan_with(&tree, spare_blocks, spare_inodes) -> Plan` (`layout`), `image::write(&plan, &tree, &file, &names)` ("The disk of a tree") |
| `squashfs` | `Image::open(reader)` (`superblock`, `root`, `inode(reference)`, `entries(&dir)`, `lookup(path)`, `file_at(path)`, `read(&file)`, `ids`, `export(number)`), `Superblock::parse`, `Compressor`, `Inode`, `Kind`, `Dir`, `File`, `Entry`, `listing(bytes)`, `Fault`, `fault(&failure)`, the ceilings `MAX_FILE`, `MAX_LISTING`, `MAX_LINK` |

Each failure is a `pod_core::Failure` at `Stage::Host`. A failure of I/O
keeps its cause, with the text `PATH: CAUSE`. The classes: `Timeout` (a run
at its limit, with the cause `Timeout`; a QMP socket that did not appear),
`Policy` (a ceiling of the store, with the cause `Refusal`), `TempFail` (a
store that broke on each try, or whose partial file another store holds),
`NotFound` and `Refused` (a status `404` or `410`, `401` or `403` of the
origin of a store), `Protocol` (a
digest that is not the pinned one, a size or a range of the origin that does
not agree, another status, a result that does not parse or has
another token, a guest that powered off with no result, a QMP refusal),
`Usage` (a name that is not 8.3, an OEM name that does not fit, a character
with no key, an empty argv), `Unavailable` (a tool that failed, a full
volume, no random bytes, a closed QMP connection), and the class of the I/O
kind.

A long name (Windows Setup reads `autounattend.xml` from the root of a
USB medium) goes in VFAT long-name entries before an 8.3 alias: the last
part first with the bit `0x40`, 13 UCS-2 units in each entry, a NUL and
then `0xFFFF` after the name, and the checksum of the alias in each entry.
The alias is the upper-case name with no space and no dot but the last,
cut to 6 characters, `~N` with the first `N` that no file has, and 3
characters of the extension (`AUTOUN~1.XML`, then `AUTOUN~2.XML`). mtools
writes the same aliases and checksums, and reads the long names back. The
reader takes a long name only for a whole chain in order with the checksum
of the 8.3 entry after it; else it shows the 8.3 name. A name of more than
32 characters, a control character, one of `"*/:<>?\|`, a character out of
UCS-2, or a space or a dot at the end is `Usage`.

The FAT16 reader does not trust the volume that the guest wrote: a cluster
outside the volume, a loop in a chain, or a size that the chain does not
hold reads as no file.

## The readiness

`ready::wait` replaces a fixed sleep. It polls the signs each `every` until
one holds, the emulator exits (`Unready::Exited`, `Unavailable`), or the
deadline comes (`Unready::Deadline`, `Timeout`, with each sign in its
text). It does not stop the emulator.

| Sign | Holds when |
| --- | --- |
| `Marker` | the mailbox file of the plan holds `WQREADY.TXT` with `WQREADY` (the agent of a provisioned image) |
| `Serial(text)` | the serial log of the plan holds `text`; each poll reads at most 1 MiB of new bytes and keeps the end of the last ones, so that a text that two polls cut is found |
| `Screen { settle }` | a QMP `screendump` (a P6 PPM) changed after the first dump and then stayed the same for `settle`; the settled screen differs from the first dump and is not blank. A change whose pixels fit in a box of `CURSOR` (32x32: a text cursor of 8x16 to 16x32, a pointer) is no change; a screen of one colour but for such a box is blank. Each dump is compared to the dump of the last change, not to the dump before. The dump is `screen.ppm` beside the QMP socket, removed after each read; a file that is no P6 PPM does not hold |
| `After(time)` | `time` passed since the start of `wait`: the fixed wait of a guest that gives no other sign. The provision starts the wait right after the spawn |

A sign that cannot be read (no QMP socket, no log at the time of a poll)
does not hold. The provision boot installs the agent, so it waits for the
screen or for a fixed time. The tests
run against stand-ins: a mailbox file, a log that grows, a QMP server on a
Unix socket that gives a script of frames, `sleep` and `sh -c 'exit 3'` as
the emulator, and a provision whose emulator exits at once. The frames are
PPM images of 640x480: a prompt with a cursor of 16x32 that blinks
settles; a black screen, a black screen with only a pointer that moved,
and the first screen again do not; boxes of 32x32 and 33x32 pixels, and
files that are no P6 PPM. `After` holds at its time and not before. The
plants `guest-ready-a-cursor-is-a-change`, `guest-ready-a-blank-screen-is-ready`,
`guest-ready-the-first-screen-again-is-ready` and
`guest-ready-after-holds-at-once` prove them.

## The warm start

`warm` saves a booted guest in keep-alive mode once, and each later run
restores it in place of a boot (PodUtils/podvm#350, item 7).

The plan has a USB mailbox (`MailboxBus::Usb`); `save`, `restore` and
`start` refuse another one with `Usage`. The restored RAM holds the cache
of the saved mailbox, so the guest takes a command only on a new medium
(T-628, call C584).

1. Make the state: `stage_idle` (the overlay, and a mailbox with the agent
   and `WQKEEP.TXT` but no token), the start of the emulator, `ready::wait`
   for `Sign::Marker`, then `save(&plan, &fingerprint(..)?, dir, wait)`.
   The save sends QMP `stop`, reads the medium in the mailbox device
   (`query-block`; after a swap it is `MAILBOX.swap`), refuses a guest
   that is not an idle agent on it (`idle`: no `WQREADY.TXT`, no
   `WQKEEP.TXT`, or a `WQGO.TXT`), sends `migrate` to
   `file:DIR/state.bin`, copies the overlay, that medium and the variable
   store, writes `fingerprint.txt` last, and sends `cont`: the guest goes
   on. The files go to `DIR.part` and get the name `DIR` at the end; a
   failed save keeps the state before it.
2. Each run: `start` restores the state, or boots cold with `stage` when
   the state is missing, stale or does not load. Both paths end with a
   running emulator and the command of the request on the medium in the
   guest (`Started::swap`: poll it, and give each next command with
   `Swap::next`).

| Step of the restore | What |
| --- | --- |
| The fingerprint | `fingerprint.txt` must be the text of `Warm::fingerprint`, line for line; else `Cold::Stale` with the first line that differs |
| The disk | a thin qcow2 overlay over `DIR/root.qcow2` at `Plan::root`; the saved overlay stays as it is |
| The mailbox | the saved one as it is, written before the emulator starts |
| The variable store | the saved one at `Plan::firmware_vars`; the store of the caller comes back when the load fails |
| The emulator | the machine line, then `-incoming file:DIR/state.bin`; `query-status` is `inmigrate`, then `paused`, then `cont` |
| The command | after `cont`: `Swap::restored`, then `Swap::next`: a new mailbox with the command, the token and the next volume id in `MAILBOX.swap`, and `blockdev-change-medium`; a refusal is a failed load |

| Input of the fingerprint | Value |
| --- | --- |
| `qemu` | the first line of `EMULATOR --version`, with the build of the package |
| `cpu` | `tcg`; under KVM `host` and the sha256 of the vendor, family, model, model name, stepping and flags of the first processor, then `kernel` and the release of the kernel of the host (`-cpu host`; `line::cpu`) |
| `firmware` | the sha256 of the firmware code |
| `base` | the digest of the base that the caller pinned (empty is `Usage`) |
| `agent` | the sha256 of the agent |
| `machine` | `argv(&plan)` with each path of a run as a fixed name (`ROOT`, `MAILBOX`, `VARS`, `QMP`, `MEDIUM0.vhdx`, ...); the memory, the CPUs, the accelerator, the options and the arguments of the caller stay |

A wrong or stale state boots cold; it never gives the answer of another
guest. An emulator that cannot migrate a device is `Unavailable` with its
reasons (`query-migrate` `blocked-reasons`), before the guest stops: QEMU
8.2 to 11.0 refuse the NVMe root disk of the plan line ("non-migratable
device"); QEMU 11.1.0 is the first release that migrates an NVMe device
(QEMU commit `9d378cab537d`, call C866). With the root disk on AHCI or
virtio-blk, QEMU 8.2.2 saves and loads the line with the USB mailbox, and
takes the swap after the load (call C585). A save that does not end within `wait`
is cancelled (`Timeout`). The path of the state is UTF-8 with no comma
(the `file:` URI), and the overlay names its base by an absolute path
(the qcow2 head is read): the copy is in another directory.

### A saved state of any machine line

`warm::line` holds the steps that know no `Plan`, for a guest of another
machine line (podvm's direct kernel boot with 9p devices). `save` and
`restore` of a `Plan` call them.

| Step | What |
| --- | --- |
| `freeze` | QMP `query-migrate` (a device that cannot migrate is `Unavailable` with its reasons, before the stop), `stop`, `Stopped::before`, `migrate-set-parameters` (a refusal keeps the default rate), `migrate` to the stream within `wait` (else `migrate_cancel`, `Timeout`; each poll of `query-migrate` waits for its answer up to the rest of `wait`, `ANSWER_WAIT` at least), `Stopped::after`, `cont`. With `fallback`, a refused `file:` save (`Protocol`, a QEMU before 8.2) is made again through `exec:cat > 'PATH'`. `Frozen::goes_on` is `Ok` where the guest runs after the save |
| `save` | `freeze` into `STREAM.part-UNIQUE`; a sync; an empty stream is `Protocol`; the `Record` into `RECORD.part-UNIQUE` and a sync; the record before goes away; the renames; a sync of the directory. A failed save leaves no partial file, and the state before stays |
| The record | `pod-guest state 1`, `transport file` or `pipe`, `bytes N`, `note KEY VALUE` for each note of the caller (a key is a word of letters, digits, `-` and `_`; a value is one line; else `Usage`), the line `fingerprint`, and the text of the fingerprint as it is |
| `check` | the record of a whole state of this fingerprint: no record, no stream, a record that does not parse or a stream of another length is `Cold::Missing`; another layout or another fingerprint is `Cold::Stale` with the first line that differs |
| `incoming` | the line of the caller, then `-incoming` and the URI of the transport of the record |
| `running` | `query-status` until the end of the load: `inmigrate` waits, `running` ends, `paused`, `prelaunch` and `postmigrate` get `cont`; another status is `Protocol`; an exit of the child that the caller gives is `Unavailable`; no end within `wait` is `Timeout` with the last error of the monitor; each `query-status` waits for its answer up to the rest of `wait` (`ANSWER_WAIT` at least) |
| `Inputs` | the fingerprint: `FORMAT`, then `KEY VALUE` for each input, the value as a JSON string. `emulator` adds `qemu` (the version line) and `cpu` (`line::cpu`); `file` adds the path, the length and the time of a file; `digest` adds the sha256 of its bytes; `machine` adds each argument of the line |

## The next command

A guest in keep-alive mode gets each next command on a new medium of a
USB mailbox (`MailboxBus::Usb`), never by a write into the image that it
has mounted (T-602, calls C542 to C544; T-630, calls C581 and C582):

1. `Swap::poll` waits for the settled result of the command before: its
   code with the token and no `WQGO.TXT` (the agent deletes the token
   after the code; a swap before the delete lets the agent delete the new
   token).
2. `Swap::next` writes a new mailbox with the next command and the next
   volume id into the other file (`MAILBOX` and `MAILBOX.swap` in turn),
   and sends `blockdev-change-medium` with `force` for the device
   `wqmbox`, named by `id` (QEMU deprecates the drive name `device`).
   Windows locks the medium that it has mounted, and QEMU changes a
   locked medium only with `force`; it then clears the lock of the guest
   and reports the same medium change.
3. The emulator reports a unit attention at the next access of the guest.
   The disk class driver marks the device for a verify; FastFAT reads the
   boot sector, finds another volume id, drops its cache with no flush, and
   mounts the new volume at the same drive letter. The agent writes
   `WQREADY.TXT` in each poll, so that access comes also when Windows does
   not poll the drive; a poll that does not find the mailbox looks for it
   again and does not end the agent.

A write into the image of a mounted mailbox does not reach the agent:
Windows reads the directory of a mounted FAT volume from its cache, and
on a fixed disk nothing tells it that the disk changed. The guest also
writes its cached sectors over the files of the host.

## The options of a plan

`Plan::options` (`Options::default()`: the mailbox run) adds to the line
of the UEFI flavour. The DOS flavour does not read them.

| Option | Arguments |
| --- | --- |
| `nic: Nic::User(UserNet { model, forwards, restrict })` | `-nic user,model=e1000e` (or `virtio-net-pci`)`[,restrict=on],hostfwd=tcp:127.0.0.1:HOST-:GUEST...` in place of `-nic none`; `Forward::local` listens on the loopback of the host |
| `virtio: [Rng, Balloon, Keyboard, Tablet]` | `-device virtio-rng-pci` (and so on), each one time |
| `media: [Medium { kind: Cdrom, .. }]` | `-drive if=none,id=cdN,media=cdrom,readonly=on,format=raw,file=PATH`, `-device ide-cd,drive=cdN,bus=ide.N`; at most 6 (the AHCI ports of q35) |
| `mailbox: MailboxBus::Usb` | `-device qemu-xhci,id=xhci` one time, `-device usb-bot,bus=xhci.0,id=wqmboxusb,serial=wqmbox`, `-device scsi-hd,bus=wqmboxusb.0,scsi-id=0,lun=0,drive=mbox,removable=on,serial=wqmbox,id=wqmbox` in place of `-device nvme,drive=mbox,serial=wqmbox`: the disk that `usb-storage` makes, with an id that QMP names |
| `media: [Medium { kind: Usb, .. }]` | `-device qemu-xhci,id=xhci` one time, `-drive if=none,id=usbN,format=FMT[,readonly=on],file=PATH` (`FMT` from the name, `plan::base_format`), `-device usb-storage,bus=xhci.0,drive=usbN,removable=on` |
| `Medium::boot` | `,bootindex=0` on the device, and `,bootindex=1` on the root disk (`nvme,drive=root,serial=wqroot,bootindex=1`); at most one medium. With no medium that boots, no device has a boot index |
| `vnc: Some(SOCKET)` | `-vnc unix:SOCKET`; `-display none` stays. A build of QEMU with no VNC (the static QEMU of static-pkgs) refuses `-vnc`: `plan::has_vnc(emulator)` reads its `-help` (`help_has_vnc(text)`: a line that starts with `-vnc `), `Plan::fit_vnc()` removes the socket there and gives the line of the cause, and the start of the emulator refuses a socket that the emulator does not list (`Unavailable`) |
| `usb_tablet: true` | `-device usb-tablet,bus=xhci.0` (an absolute pointer that Windows knows with no driver) |
| `serial_socket: Some(SOCKET)` | `-chardev socket,id=serial0,path=SOCKET,server=on,wait=off,logfile=SERIAL,logappend=on`, `-serial chardev:serial0` in place of `-serial file:SERIAL` |
| `channels: [Channel { name, socket }]` | `-device virtio-serial-pci,id=vser` one time, `-chardev socket,id=chanN,path=SOCKET,server=on,wait=off`, `-device virtserialport,bus=vser.0,chardev=chanN,name=NAME` (`QGA_CHANNEL` for the guest agent) |
| `hyperv: true` | `-cpu host,hv_relaxed,hv_vapic,hv_spinlocks=0x1fff,hv_vpindex,hv_runtime,hv_synic,hv_stimer,hv_reset,hv_frequencies,hv_time,hv_tlbflush,hv_ipi` under KVM; under TCG the CPU stays `max` |

The accelerator line is `-accel kvm`, or under TCG
`-accel tcg,thread=multi,tb-size=512` (`Accel::line`, `plan::TB_SIZE_MIB`:
a translation cache of 512 MiB, where QEMU takes 1 GiB). The RAM line
follows `-m` under both: `-object
memory-backend-ram,id=pod-guest.ram,size=MIBM,share=off -machine
memory-backend=pod-guest.ram` (`plan::ram_argv`, `plan::RAM_ID`):
anonymous private memory, which takes transparent huge pages. The Linux
guests of podvm take the same lines.

`Options::check()` refuses with `Usage`: a port 0, one port of the host
forwarded two times for one protocol and address, a socket path that is
empty, longer than 107 bytes or has a NUL, a medium with no path, more
than 6 CD-ROMs, two media that boot first, a virtio device two times, and
a channel name that is empty, has a byte other than ASCII letters, digits,
`.`, `_` and `-`, or comes two times. The start of the emulator calls it.
A comma in a path of an option list (`-drive`, `-chardev`, `-vnc`) is
written as two commas.

A boot index makes QEMU give OVMF a boot order, and OVMF deletes each boot
entry that the order does not name (`SetBootOrderFromQemu` of
`OvmfPkg/Library/QemuBootOrderLib`). The root disk is in the order after
the medium, so that the entry that an installer writes for it stays: a
medium that returns (the "Press any key" prompt of a Windows CD times
out) falls through to the installed system.

## The store

`fetch::store(&mut origin, dest, want, ceiling, tries)` writes the object
of the caller's HTTP client to `dest`:

* The bytes go to `NAME.part` beside `dest`, under an exclusive lock
  (`Refusal::Busy` for a second store). `dest` gets its name only after
  the size and the sha256 match.
* A break (an error of the origin, a body that ends before its declared
  size, a status `408`, `429` or `5xx`) takes one of `tries` and resumes
  with `Range: bytes=N-`. A `206` must start at `N`, and its
  `Content-Length` must be the size of its `Content-Range`
  (`Refusal::Range`). A `200` starts the file again from zero. A `416`
  with the size of the file (`bytes */SIZE`) is a whole file.
* The size of the object comes from `Content-Length` of a `200` or the
  total of a `Content-Range`. It must stay the same in each answer, and a
  body must not pass it (`Refusal::Size`). The ceiling of the entry holds
  for the declared size and for the bytes that come.
* A partial file of an earlier call is resumed only when `want` pins the
  digest: with no pin, a resume can join two versions of the object.
* A refusal of the bytes (a ceiling, a size, a range, a digest) removes the
  partial file. A break on the last try (`Refusal::Broken`, `TempFail`) and
  another status keep it, so that a later call resumes. A partial file with
  no byte goes.

The caller adds the check of free disk, `RLIMIT_FSIZE` (in `Ceiling`) and
the progress line.

## The modloop

A distribution ships the modules of its kernel as a squashfs image beside
the kernel (Alpine: `boot/modloop-virt`, xz, blocks of 128 KiB). When
`squashfs.ko` is in that image only, the guest cannot mount it. The host
calls `modloop::modules(File::open(path)?, "6.12.115-0-virt", ["tun",
"wireguard"])` and puts the set into the initramfs or a second disk of the
guest: each `Module` under its `path`, and `dep` as `modules.dep`.

* The set: each name, and each dependency of `modules.dep`, each one time,
  in load order (each dependency before its dependents; the dependencies
  of a line from its end, as modprobe loads them). `-` and `_` are the
  same in a name, as in kmod. A name of `modules.builtin` goes into
  `builtin` and needs no file. A name that is neither is
  `Fault::Unknown(name)`, class `NotFound`. A dependency loop, a line with
  no colon, a second line of one module, a path that is absolute or has
  `.` or `..`, and a file of the release that is not UTF-8 text are faults.
  The walk keeps a stack of its own.
* The release: `modules/RELEASE` (a modloop), else `lib/modules/RELEASE`
  (a root file system). Each module file is copied as it is: `.ko`, or `.ko.gz`,
  `.ko.xz`, `.ko.zst` for the guest's kmod.
* The input is a `Read + Seek`. The reader reads the superblock, the
  tables that a call needs, and the blocks of `modules.dep`,
  `modules.builtin` and of each module, not the whole image (2.2 MB of
  modules from the 21 MB modloop of Alpine 3.22.8).

The squashfs reader is for the read path only. It takes squashfs 4.0
with xz (`xz4rust`, Rust with no unsafe code): LZMA2, with or without a
BCJ filter (x86, which mksquashfs puts on some blocks of executable code;
also ARM, ARM64, ARM-Thumb, PowerPC, IA-64, SPARC and RISC-V). Each stream is one block, with a crc32 check, and decodes
to the length that its table gives; bytes after its end are a fault, as in
the kernel. The dictionary is the one of the compressor options (2^n or
3 × 2^n, at most the block size), else the block size: a stream that asks
for more is a fault, not an allocation. A stored block needs no decoder,
so an image of another compressor reads as far as its blocks are stored.
Links are not followed; xattrs are not read.

The reader trusts nothing in the image: each offset and each size is
checked against `bytes_used`, a name of a listing is one part of a path,
and a ceiling holds before each allocation (a file 64 MiB, a listing 16
MiB, a link 4 KiB, the cache of metadata 8 MiB, a set 256 MiB). The memory
of a file and of a listing grows with the blocks that read, at most to
double, so a size that the image does not hold allocates little. Each
failure is a `pod_core::Failure` with a cause `squashfs::Fault` or
`modloop::Fault` (its text starts with `modules: `): `NotFound` for a path, a release or a name that is not
there, `Unsupported` for a version or a compressor, `Policy` for a
ceiling, `Usage` for a release that is not one part of a path, `Protocol`
for the rest.

## The module tree

A guest that boots the kernel of an image takes its modules from the
`/lib/modules/RELEASE` of the image. The caller reads the texts and calls
`modloop::closure(dep, Some(builtin), config, &wants)`, with
`Want::need("virtio_blk", "the root disk")` for each driver:

* A driver is a module when `modules.dep` lists it, built in when
  `modules.builtin` lists it or the config sets its symbol to `y`, and
  missing otherwise. `load` has the modules in the order of the modloop
  (each dependency before its dependents, each one time); `builtin` has
  the built-in drivers of the list; `missing` has each missing driver one
  time, with each `by` that needs it, its symbol (`symbol(name)`, or
  `Want::with_symbol`) and its value in the config (`n` when the config
  does not set it). `Missing` shows as `ext4 (CONFIG_EXT4_FS is not set)
  for the root disk`. An optional driver (`Want::optional`) is loaded
  when it is a module and is never missing.
* The faults of the texts are those of the modloop: a loop, a line with
  no colon, a second line of one module, a path out of the release.
* `read_module(path)` gives the bytes of a `.ko`, `.ko.gz`, `.ko.xz`
  (crc32 or crc64 check) or `.ko.zst`, decompressed, so that the guest
  kernel needs no decompressor. The file and its bytes decompressed are
  each at most `MAX_MODULE` (64 MiB): more is `Fault::ModuleTooLarge`,
  class `Policy`; bytes that do not decompress are `Fault::Module`, class
  `Protocol`. `decompress(name, raw, max)` takes bytes that the caller
  read from an archive.

## The config of a kernel file

A kernel with `CONFIG_IKCONFIG=y` keeps its config in its file, as a gzip
blob between the marks `IKCFG_ST` and `IKCFG_ED`. The host reads the file as
data and never runs it.

* `modloop::kernel_config(bytes)` gives the config text, or `None` when the
  kernel has no blob. `kernel_config_file(path)` reads the file first
  (at most `MAX_KERNEL`, 256 MiB).
* A bzImage holds its payload at the offset of its setup header (boot
  protocol 2.08 or newer); the payload is gzip, xz or zstd and is decoded
  first. An arm64 Image holds the blob in clear text; a gzip, xz or zstd
  kernel file is decoded; an ELF kernel is searched as it is. The decoded
  kernel is at most `MAX_KERNEL` and the config at most `MAX_CONFIG` (16
  MiB): more is `Fault::KernelTooLarge`, class `Policy`.
* A blob cut short, a blob that is not gzip, a payload that does not
  decode, an old bzImage, and a payload of lzma, lz4, bzip2 or lzo are
  `Fault::Kernel`, class `Protocol`.
* `Tree::from_config(text)` is the tree of a config alone: a symbol set to
  `y` is `Have::Builtin`; a symbol set to `m` needs the module tree, so it
  is `Have::Missing` and `config(symbol)` gives `m`. `guest_drivers()` gives
  `Have` for each of `GUEST_DRIVERS` (`9p`, `9pnet_virtio`, `virtiofs`,
  `overlay`, `fuse`, `ext4`, `erofs`, `virtio_blk`, `virtio_net`,
  `virtio_console`, `vsock`).
* The native kernels of podos publish their config as a file with the role
  `kconfig`; read it first, and read the `IKCONFIG` of the kernel file when
  no such file exists.

## The ext4 disk

`ext4::write_empty(&file, bytes, &names)` makes a disposable disk for a
guest: the writable layer of its root, its working directory. The caller
opens a new empty file and gives it to the guest as a raw disk; a write of
the guest past the size fails with `ENOSPC` in the guest.

* The layout is that of `mke2fs -t ext4 -O
  ^has_journal,^flex_bg,^metadata_csum,^resize_inode -b 4096 -I 256 -m 0`:
  4 KiB blocks, 32-bit block numbers, groups of 32,768 blocks, one inode
  for each 16 KiB, `sparse_super`, `filetype`, `extents`, `dir_index`,
  `ext_attr`, `large_file`, `dir_nlink`, `extra_isize`, no journal, no
  checksums, no reserved blocks. The root directory and `lost+found` have
  one block each. A last rest of the size that cannot hold its group
  metadata and 50 data blocks is left out of the file system.
* Only the superblock and its copies, the group descriptors, the bitmaps,
  the two directory inodes and the two directory blocks are written. The
  inode tables and the data blocks stay holes, so a disk of 64 MiB takes
  less than 1 MiB of the host.
* The size is 64 MiB (`MIN_BYTES`) to 16 TiB less one block
  (`MAX_BYTES`), a whole number of 4096-byte blocks. Another size, a
  label of more than 16 bytes or with a NUL byte, and a file that is not
  empty are `Usage` failures that name the value. `Layout::of(bytes)`
  gives the same refusal with no file, so a caller can refuse a size
  before other work. An I/O failure has the class of its kind; the caller
  removes the file.
* The host must hold each byte that the guest can write: a write past the
  free space of the host is `EIO` in the guest, not `ENOSPC`. The caller
  checks the free space before it makes the disk.
* A caller that writes a full file system itself (podvm's read-only disk
  of the tree of an image) takes the parts: `Layout::fit(data, inodes)`
  gives the fewest groups that hold `data` blocks beside their metadata
  and `inodes` inodes, with no free block to spare (more than 16 TiB is a
  `Usage` failure); `bitmap(used, valid)` gives a bitmap block; and
  `write_heads` writes the superblock, its copies and the descriptors with
  the counts of each group that the caller gives (the superblock holds
  their sums). Counts that are not one for each group, or that a group
  cannot hold, are `Usage` failures.


## The disk of a tree

`ext4::image` writes an ext4 disk of the tree of an extracted image with
no root and no tool of the host: the root disk of a guest, or the
writable root of a virtual machine.

```rust
let mut tree = Tree::walk(&rootfs, &meant)?;
tree.put("/opt/agent", Kind::Reg { src, size }, 0o755)?;
let plan = image::plan_with(&tree, spare_blocks, spare_inodes)?;
file.set_len(plan.layout.blocks * ext4::BLOCK)?;
image::write(&plan, &tree, &file, &names)?;
```

* `Tree::walk` takes each directory, regular file, link, FIFO and device
  of the tree (not a socket), each hard link as one node, the time of
  each file, and the attributes `security.capability`, `user.*` and the
  POSIX ACLs on the tree. `Meant` gives what the image meant where the
  tree differs, by the path with no leading `/`: the owner and the mode
  (the sidecar `.meta.jsonl` of `pod-extract`), and each attribute that
  the extraction could not set (its value wins). A path with no row is
  root's, with the mode of the tree. A file or a directory that its owner
  cannot read is read with the owner's bits, and its mode goes back.
* A `security.capability` of the tree goes onto the disk as v2: a v3
  value (an extraction in a user namespace sets the host uid of the root
  of that namespace as its root id, and the kernel of a guest ignores
  it) loses its root id and keeps its flags and sets; v1 and v2 stay. A
  value that is not v1, v2 or v3 of its size is `Data`, with the path. A
  value of `Meant` stays byte for byte, and a hard link has the value of
  its first name.
* `Tree::put` puts a file of the caller at a path: each missing directory
  above it comes with mode 0755, root's; a file of one name is replaced in
  place, and a hard link keeps its other names. A part above it that is
  not a directory, a directory at the path, and `.` or `..` are `Usage`.
* `image::plan` sizes the layout to the tree with no free block;
  `plan_with` adds free blocks and inodes. A link target of 0 or more
  than 4095 bytes, an attribute with no prefix of ext4, a bad POSIX ACL,
  and attributes that one block of 4 KiB does not hold are `Data`, with
  the path.
* `image::write` writes into a file of zeros of `plan.layout.blocks`
  blocks. A block of zeros of a file stays a hole. A file that changed
  after the walk is `Data`, with its path. The heads carry the time of
  the newest file, so one tree and one `Names` give the same bytes. The
  file system has no journal, no `lost+found` and no checksums.


## The qcow2 file

`qcow2::write(&raw, &out)` writes the raw disk `raw` as a qcow2 file of
version 3 into the new empty file `out`, with no tool of the host:
incusd takes the disk of a VM image as qcow2 only.

* 64 KiB clusters and 16-bit reference counts, in this order: the header,
  the L1 table, the reference count table, the reference count blocks,
  the L2 tables and the data clusters. Each cluster of the file has the
  count 1, and each L1 and L2 entry has the flag COPIED.
* A cluster of the raw disk that has only zeros is not in the file: a
  reader gets zeros. The holes of a sparse raw disk are passed over with
  `SEEK_DATA` and `SEEK_HOLE` where the file system has them.
* A raw disk of no byte, or of a size that is not a whole count of
  sectors of 512 bytes, is `Usage`.
* `qcow2::write_disk(&disk, &out)` writes a `Disk` of parts: bytes, or the
  first bytes of a file, each at an offset of the disk, and zeros
  elsewhere. A partition table is bytes before and after the file of its
  file system (the GPT of the root disk of an incus VM). Each part starts
  on a cluster and shares no cluster with the part before it; a part that
  does not, or that ends past the disk, is `Usage`.

## Parity

Against podvm `crates/podvm-windows` at `6cd3442`:

| Capability of podvm | Here |
| --- | --- |
| [x] `Plan`, `Accel`, `accel_for`, `argv`, `base_format`, `overlay_argv`, `commit_argv` | `plan`, the same; `commit_argv` is `convert_argv` (T-266) |
| [x] `Request`, `Outcome`, `mailbox`, `outcome`, `stage`, `run`, `stop`, `provision` | the same, with `&Settings` first where a name or a place is used |
| [x] `Stop` and its text; `Error::Timeout(d, stop)` | `Timeout { after, stop }` in the chain of a `Failure` (`timeout_of`); the text is the same |
| [x] `Error::{NoEmulator, Io, BadResult}` | `Failure` with the same text (`NoAcceleration` was not used) |
| [x] The per-run directory, `scratch_of`, `cleanup`, `RunGuard`, `SCRATCH_PREFIX` | `Settings::{scratch_root, scratch_prefix}`; `RunGuard` keeps a copy of the settings |
| [x] `PODVM_WINDOWS_KEEP`, `XDG_RUNTIME_DIR` | `Settings::keep`, `Settings::scratch_root` (podvm reads the variables) |
| [x] The marker `podvm` (`podvm-dos` for DOS), the OEM name `PODVM` | `Settings::{marker, oem}` |
| [x] `base_cache`, `dos::base_cache` (`PODVM_WINDOWS_BASE`, `PODVM_DOS_BASE`, `~/.local/share/podvm/windows/`) | stay in podvm |
| [x] `cap_status` (docker's 0 to 124) | stays in podvm |
| [x] The emulator in a process group; QMP `quit`, `SIGKILL` to the group, a bounded reap; the error stream in a file | `emulator` (public now) |
| [x] `agent` (the scripts, the names, `command_file`, `command_from_argv`, `quote`, `parse_code`, `nonce`) | the same; `nonce` gives a `Result` and takes `pod_core::entropy` |
| [x] `dos` (the machine line, the stage, the boot keys, the typed lines, the poll) | the same; a line with a character that has no key is refused before the first key (podvm typed the part before it) |
| [x] `fat16` | the same; `put` gives a `Failure`; the OEM name is a setting; a chain that leaves the volume, loops or does not hold its size reads as `None` (podvm read past the image and panicked) |
| [x] `fetch` (`Ceiling`, `check_declared`, `store`, `FetchError`) | `FetchError` is the cause `Refusal` of a `Failure`; `store` takes an `Origin` (`Stream` for one reader) and resumes by Range (PodUtils/podvm#350) |
| [x] `qmp` | the same; `keys` of `lib.rs` is `qmp::key` |
| [x] The tests: 60 unit tests | 58 with their names; the tests of `base_cache` and `cap_status` stay in podvm; 7 new |

Against podvm `crates/podvm/src/machine/guest/disk/ext.rs` at `9c1edb5`
(T-1500, PodUtils/podvm#680):

| Capability of podvm | Here |
| --- | --- |
| [x] `Layout::of(bytes) -> Result<Layout, String>`, `has_super`, `free_blocks`, `inodes`, `BLOCK` | `ext4::Layout::of -> Result<Layout>`; the bounds of podvm's parser are in the crate: less than 64 MiB and a size that is not a whole number of blocks are refused (podvm cut a size to whole blocks) |
| [x] `write(&file, &layout, uuid, seed)` on a file of the size | `write_empty(&file, bytes, &names)`: the crate sets the length and refuses a file that is not empty |
| [x] the label `podvm-disk` | `Names::label`, at most 16 bytes |
| [x] the UUID and the hash seed from `/dev/urandom` (`disk.rs`, `random`) | `Names::random` from `pod_core::entropy` |
| [x] `s_block_group_nr` of a copy | 65535 for a copy past group 65535, as mke2fs (podvm wrote the low 16 bits) |
| [x] The tests of the layout, of the sparse file and of `e2fsck` | with their names; 4 new: the refusals by name, the group number of a far copy, the names in the superblock, the free counts against the bitmaps |
| [x] At `797efc1` (podvm `a00e3a4`, T-1518): `Layout::fit`, `write_heads` with the `Counts` of each group, `Names` with a label, `bitmap`, `put16`, `put32`, `now`, the public layout methods and constants | the same, with `Counts` a struct and the refusals of `write_heads`; `put16`, `put32` and `now` stay in podvm; `e2fsck` of a fit layout is a test |

## Adoption map (podvm)

| Old path | New path |
| --- | --- |
| `podvm_windows::{Plan, Accel, accel_for, argv, commit_argv (now convert_argv), overlay_argv, Request, Outcome, Stop, Fat16, Ceiling, Code, outcome, stop, scratch_of}` | `pod_guest::*`, re-exported by `podvm_windows` |
| `podvm_windows::{agent, fat16, fetch, plan, qmp}` | `pod_guest::{agent, fat16, fetch, plan, qmp}`, re-exported |
| `podvm_windows::{stage, run, provision, cleanup, scratch_dir, mailbox}(...)` | `pod_guest::*(&settings, ...)`; podvm keeps its functions as calls with `podvm_windows::settings()` |
| `podvm_windows::RunGuard::arm(&plan)` | `pod_guest::RunGuard::arm(&settings, &plan)`; podvm keeps `RunGuard::arm(&plan)` |
| `podvm_windows::SCRATCH_PREFIX`, `PODVM_WINDOWS_KEEP`, `XDG_RUNTIME_DIR` | `Settings::{scratch_prefix, keep, scratch_root}`, podvm's values in `settings()` |
| the marker `podvm`, the OEM name `PODVM` | `Settings::{marker, oem}`; `podvm_windows::dos::stage` gives the marker `podvm-dos` |
| `podvm_windows::Error`, `Error::Timeout(d, stop)` | `pod_core::Failure`; `podvm_windows::timeout_of(&e)` gives `Timeout { after, stop }` |
| `podvm_windows::FetchError` | `pod_guest::fetch::Refusal`, the cause of the `Failure` (`fetch::refusal`) |
| `podvm_windows::agent::nonce() -> String` | `-> Result<String>`; podvm reads a failure as a runtime error |
| `podvm_windows::keys` (private) | `pod_guest::qmp::key` |
| `podvm_windows::{base_cache, cap_status}`, `podvm_windows::dos::base_cache` | stay in podvm |
| `podvm_windows::dos::{argv, run, batch_from_argv, DEFAULT_MEM_MIB, CPUS, ...}` | `pod_guest::dos::*`, re-exported by `podvm_windows::dos` |
| `crates/podvm-windows/src/{agent,dos,emulator,fat16,fat16/tests,fetch,plan,provision,qmp,scratch}.rs` | leave podvm |

The disk of `--storage-opt size=` (T-1500): podvm adds `pod-guest` to
`PodUtils/podvm:crates/podvm/Cargo.toml` at the tag that carries `ext4`.

| Old path | New path |
| --- | --- |
| `machine::guest::disk::ext::Layout::of(bytes)` in `refusal` | `pod_guest::ext4::Layout::of(bytes)`; the text of the `Failure` is the reason |
| `machine::guest::disk::random()` and `ext::write(&file, &layout, uuid, seed)` after `file.set_len(bytes)` in `make` | `pod_guest::ext4::write_empty(&file, bytes, &Names::random("podvm-disk")?)` on the new file |
| the tests `the_superblock_copies_are_in_the_sparse_groups`, `a_layout_has_room_in_each_group`, `e2fsck_finds_no_fault_in_the_disk` | `pod_guest::ext4` tests; `the_disk_is_a_sparse_file_of_the_size` stays for `make` |
| `ext::{Layout::fit, write_heads, bitmap, BLOCKS_PER_GROUP, INODE_SIZE, FIRST_INO, ROOT_INO}` and the layout methods in `image.rs` and `root.rs` | `pod_guest::ext4::*`; `write_heads` takes `&[Counts]` (a struct, not a tuple) and `&Names` (`hash_seed`, a `String` label) and gives a `Failure` |
| `ext::{put16, put32, now}` in `inode.rs` and `image.rs` | stay in podvm |
| `crates/podvm/src/machine/guest/disk/ext.rs` | leaves podvm |

The disk of a tree (T-1676, PodUtils/podvm#705 ask 1):

| Old path | New path |
| --- | --- |
| `machine::guest::disk::tree::{Tree, Node, Kind}`, `Tree::put` | `pod_guest::ext4::tree::*`; each error is a `Failure` |
| `tree::Tree::walk(rootfs)` | `Tree::walk(rootfs, &Meant::from_sidecar(&text)?)` with the text of `.meta.jsonl` (empty when it is not there); `incus::image::intended` and `incus::xattrs::unset_of` are `Meant::owners` and `Meant::unset` |
| `image::{plan, plan_with, write, Plan}` | `pod_guest::ext4::image::*`; `write` takes `&ext4::Names` (`hash_seed`, a `String` label) |
| `disk/{image,inode,tree}.rs`; the tests `the_root_disk_keeps_each_kind_of_file_and_each_attribute`, `the_plan_refuses_what_the_disk_cannot_hold`, `the_extents_of_each_count_of_runs` | leave podvm |
| `podvm_extract::tree::with_owner_bits` in `root.rs` and the copies of a tree | stays in `podvm-extract` |
| `incus::vm::qcow2::{write, Layout, used_clusters, CLUSTER, L2_ENTRIES, REFS_PER_BLOCK, COPIED}` (T-1677) | `pod_guest::qcow2::*`; `write` gives a `Failure` |
| `incus::vm::qcow2::{Part, Disk, write_disk}` (podvm `a99eacb`, T-2370) | `pod_guest::qcow2::{Part, Disk, write_disk}`; `Disk::new` gives a `Failure`; `disk.size` is `disk.size()` |
| `crates/podvm/src/incus/vm/qcow2.rs`; the qcow2 half of `the_disk_of_a_vm_holds_the_image_the_agent_and_room` | leave podvm |

## Tests

`cargo test -p pod-guest`. The unit tests use a temporary directory each.
The tests of the agent walk `AGENT_CMD` line by line over a mailbox of
names and texts (`src/agent/tests.rs`): the order of the marker, the
command, the result and the shutdown, the keep-alive loop over three
tokens, the 600 tries with no mailbox, and a swap of the medium (a time
with no marker, then a new medium with the next token; the marker is
written in each poll). The walk has a clock: the 600 tries take about 600
s with a `ping` that waits and with one that fails at once
(`the_probes_wait_about_one_second_each_also_when_ping_fails`, plant
`guest-t640-nap-does-not-wait`), a mailbox that comes online after 120
tries is found with no `ping`, and refused shutdowns are tried again and
logged (`the_agent_tries_the_shutdown_again_until_windows_takes_it`, plant
`guest-t640-one-shutdown`). A line that the walk does not know fails the test.
The tests with a fake emulator run `/bin/sh` and skip with a line
`skipping, REASON` where it is missing. A stop test reads a script with
`/bin/sh`, so that no test executes a file that a test thread just wrote
(`ETXTBSY`). `a_real_emulator_answers_qmp_and_leaves_no_process` starts
`qemu-system-x86_64 -M none -accel tcg` (and `-accel kvm` where `/dev/kvm` opens) with a bound on each wait, checks
the QMP handshake and a request, stops it and checks that no emulator
stays; they skip as the text above says. `guest.yml` runs them on a runner with
QEMU, each week and by hand (`docs/design.md`, section 9).
`provision::tests::a_provision_whose_keys_fail_leaves_no_emulator` runs
`provision` with a stand-in emulator and a QMP stand-in that refuses each
`send-key`, and checks that no emulator stays after the failure; the plant
`guest-t622-guard-leaves-the-emulator` proves it.
`evidence::tests::a_run_that_times_out_keeps_a_screen_from_before_the_stop_and_its_logs`
runs `run` with a stand-in emulator and a QMP stand-in that ends at
`quit`, as an emulator that exits, and checks the screen, the copies of
the serial log, the error stream and the mailbox, the directory in the
text and what the mailbox tells; the plant `guest-t640-screen-after-the-stop`
proves it. `a_run_with_no_evidence_directory_takes_no_screen` checks that
the default takes no screen and writes no file.
`plan::options::tests::a_medium_that_boots_first_keeps_the_root_disk_in_the_boot_order`
checks the boot index of the root disk with a CD-ROM and a USB medium that
boot first, and no boot index with no such medium; the plant
`guest-boot-medium-drops-the-root-disk` proves it.

The tests of the warm start (`src/warm/tests.rs`, `src/warm/tests_start.rs`)
check the fingerprint (no path of a run, each option, one line for each
input, the CPU of the host, the version of a stand-in emulator), the
restore line, the idle agent, and the save and the load against a QMP
stand-in on a Unix socket (each file, the order of the requests, a blocked
device, a command on the mailbox, a failed migration, a relative base, a
status after the load, an emulator that exits, no medium in the mailbox
device; the save copies the medium in the guest, not the file of the
plan). The fallback runs `start` with `true` as `qemu-img`: no state, a
stale state and a state with a file missing boot cold, and so does a
state whose emulator (`/bin/sh`) exits during the load, with the store of
the caller back; a stand-in emulator with a QMP stand-in starts warm with
the saved mailbox as it is and then swaps in the command on a new medium
with the next volume id; a plan with an NVMe mailbox is refused by `save`,
`restore` and `start` with no request. Two tests in `src/warm/live.rs`
start the QEMU of the host with a firmware of `hlt`: the plan line with
its root disk on AHCI saves, loads with the saved mailbox, runs, takes
the command on a new medium (`-compat deprecated-input=reject`), and a
stream cut short ends the emulator; the plan line saves from QEMU 11.1
and starts warm, and an older QEMU (also 11.0) refuses the save with a
reason that names the NVMe device and `start` boots cold.

The tests of the next command (`src/swap/tests.rs`) check the settled
result (no swap while `WQGO.TXT` is on the medium), the refusal of an NVMe
mailbox, the new medium in the other file with another volume id and the
request of the change against a QMP stand-in, a refusal of the emulator
that keeps the medium and the token, two swaps against a stand-in that
refuses a change with no `force` while the guest locks the medium and
refuses the argument `device`, and the lock of the device `wqmbox` in its
own entry of `query-block`.
`a_real_emulator_changes_the_medium_of_a_usb_mailbox` starts the QEMU of
the host with the plan line of a USB mailbox, a firmware of `hlt` and
`-compat deprecated-input=reject`, swaps two times, and reads the new file in `query-block`; it skips where
no `qemu-system-x86_64` or `qemu-img` is on `PATH`.
`a_real_emulator_changes_a_medium_that_the_guest_locked` starts the QEMU
of the host with a firmware of 93 bytes that locks the medium of an ATAPI
drive `wqmbox` again and again, with `-compat deprecated-input=reject`, checks the refusal of a change with no
`force`, and swaps two times; it skips where no `qemu-system-x86_64` is
on `PATH`.
`tests/windows_keep_live.rs` (ignored; `guest-windows.yml` runs it by
hand under KVM) installs Windows Server 2019 Server Core from the
evaluation ISO with the agent, runs six cold boots of `run` on the
installed disk (each with its own overlay, variable store, NVMe mailbox,
command and limit of 600 s; a line `RESULT: cold boots: N of 6 reached
their outcome`; the evidence of a run that timed out goes into the
artifact of the job), runs a first command and two next commands
on new media, prints the lock of the medium before each swap, checks the
three outcomes, and prints if a write into a
mounted USB and a mounted NVMe mailbox reached the agent.

The tests of the store (`src/fetch/tests/stand.rs`) run against the HTTP
stand-in of `pod-testkit` on the loopback, with a small HTTP/1.1 client
whose body is the rest of the connection, so that the store and not the
client checks each size: a body that breaks once and resumes by Range, a
partial file of an earlier call (pinned and not pinned), a `200` to a
Range, a body past its `Content-Length`, a `206` from another offset, a
`Content-Range` that disagrees with its `Content-Length`, an object whose
size changes between two answers, a range over the ceiling, a `416` of a
whole file, a `404` and a `503` on each try. They skip where the host has
no loopback.

The tests of the modloop build their images with the test writer of
`src/squashfs/writer.rs` (stored metadata in blocks of a chosen size, so
that an inode or a listing crosses blocks; stored, sparse and xz blocks;
fragments; an export table). Its xz blocks come from the fixtures of
`tests/fixtures/squashfs/`, which `make.py` writes with Python's lzma:
4 KiB of x86 code with the x86 BCJ filter, and 1,000 bytes with LZMA2
only. Each malformed image is a test of its fault, and 3,000 mutations of
an image read to a value or a fault. The ignored test
`write_the_fuzz_seeds` writes the seeds of the fuzz target
`squashfs_image`.

`tests/modloop_live.rs` (ignored; `live.yml` runs it each day) reads the
modloop of Alpine 3.22 that `POD_GUEST_MODLOOP` names: it walks each
directory and file, the id and export tables, counts the xz streams that
it decoded and those with the x86 filter, and takes the module set of
`nf_tables nft_nat sch_netem wireguard tun veth nf_nat`. On the
`modloop-virt` of Alpine 3.22.8 (2026-11-11): 1,016 streams, 8 with x86
BCJ, 939 files of 114,162,529 bytes; the set has 20 modules of 2,194,724
bytes for `6.12.115-0-virt`.

The tests of the ext4 disk (`src/ext4/tests.rs`) write disks under the
temporary directory and remove them: the refusal of each size out of
the bounds by name, the copies of the superblock in the sparse groups,
the layout of each shape (one group, 8 groups, a rest left out, 131,072
groups), the group number 65535 of a copy past group 65535, a sparse file
of the size and the refusal of a file that is not empty, the names in the
superblock and its copy, a source with no random bytes, and the free
counts of the superblock and of each descriptor against the clear bits of
the bitmaps. `e2fsck_finds_no_fault_in_the_disk` runs `e2fsck -f -n` on a
disk of 64 MiB and on a disk of 9 groups (copies in groups 1, 3, 5 and 7);
it finds `e2fsck` in `PATH`, `/usr/sbin` or `/sbin`, and skips with a
line `skipping, REASON` where the host has none. The plant
`guest-ext4-free-blocks-count-wrong` (one free block too many in each
group descriptor) fails it and the test of the free counts.

The tests of a `security.capability` (filter `capability`):
`a_capability_of_the_tree_becomes_v2` gives each revision and each
malformed value to the conversion, and
`a_capability_of_the_caller_stays_byte_for_byte` walks a v3 value of
`Meant` on a hard link. `tests/capability_tree.rs` (no libtest) puts v3
with a root id that is not 0 on a tree: as root directly (and v2 too), as
another user by a child of the binary in a user namespace of one id. The
walk and the disk (read with `debugfs` where the host has it) hold v2,
also for a hard link, and the value of the caller stays. Where the kernel sets no v3 value, the test says
`skipping`. The plant `guest-t2276-capability-v3-copied` (the walk copies
v3) fails the conversion test.

## Sources

`SOURCES` lists each imported file of podvm with its blob, and the
`check-sources.py` check compares them with podvm's `main`.
