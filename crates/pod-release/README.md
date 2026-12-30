# pod-release

The release of a product of PodUtils: its index, the check of its
signature and of its files, and the self-update of a running binary.

* T-104 (GitHub #35 A-X-13, GitHub #36 G-11, githome's G-34 on GitHub
  #223): one release index for each release of each product, its writer
  for CI (`scripts/release-index.py`, call C793) and one verifier.
* T-880 (the ruling "Shared code"): the update of a running binary from
  podnet (`src/update.rs`, `src/update/`) and podssh
  (`crates/podssh-cli/src/update/`), from the better of the two copies.
* T-965 (githome's G-34, A-X-24, PodUtils/podrunner@T-562): the verifier as the
  static binary `pod-release` (feature `cli`), an asset of each release of
  podcrates, for a CI with no Rust and for an installer (calls C804 to
  C807).
* T-964: the bundle of Rekor v2: the inclusion proof with its signed
  checkpoint, and the RFC 3161 timestamp of Sigstore's timestamp
  authority (call C820).
* T-977 (PodUtils/podvm#604, the ruling "Shared code"): the pinned fetch
  of a static tool that a project runs (`tool`; gVisor's `runsc` for
  podvm).
* T-2062 (PodUtils/podvm#729, PodUtils/podos#8): the check of a release of
  podos, whose release workflow signs on the branch `main`
  (`Identity::github_branch`, `pod-release verify --branch`), for podvm
  and podinit.
* T-2063 (PodUtils/podvm#729, PodUtils/podos#5): one reader of the
  manifest `TARGET-artifact.json` of a target of podos (`manifest`), for
  podvm, podinit and podrunner.
* T-2279 (PodUtils/podos#16): the manifests of the hypervisors and
  emulators of podos, `NAME-ARCH-artifact.json` (`manifest::Kind::Build`).
* T-3001 (GitHub #308, PodUtils/podos#26 ask 3): the manifests of the
  images of podos (`IMAGE-ARCH-artifact.json`, `manifest::Kind::Image`) and
  of the set of kernels and images of each architecture
  (`set-ARCH-artifact.json`, `manifest::Kind::Set`) with one digest
  (`manifest::set_digest`); schema `schemas/podos-artifact.v1.schema.json`.
* T-2260: the bind of a release of a branch signer to its tag by the
  commit of the leaf (`Identity::at_commit`, `pod-release verify
  --commit`).

## Use

```rust
use pod_release::{Identity, Roots, verify::verify_dir};

// The identity is the product's: its release workflow at the tag.
let who = Identity::github("PodUtils/podnet", "release.yml", "v0.80.0");
let checked = verify_dir(dir, &who, &Roots::sigstore())?;
// checked.files: each file of SHA256SUMS in dir, checked;
// checked.missing: each one that is not there; checked.index: the index.
```

A release of podos (podvm, podinit): the release workflow of podos signs
`SHA256SUMS` on the branch `main`, not on a tag. Use the branch identity
with the commit of the tag. A `release-index.json` of a branch signer is
refused without the commit: its `commit` must start with the commit of the
identity, and the `SHORT` of its version `NAME-DATE-SHORT` must be a
prefix of the commit of the identity.

```rust
// The tag podos-20261204-30d303b ends with the start of its commit.
let who = Identity::github_branch("PodUtils/podos", "release.yml", "main").at_commit("30d303b");
let checked = verify_dir(dir, &who, &Roots::sigstore())?;
```

```sh
pod-release verify --repo PodUtils/podos --branch main --commit 30d303b DIR [FILE...]
```

The branch identity names no tag. Each release of podos has the same
signer, so with no commit an older release also verifies. The commit binds
the files to the tag: the leaf names the commit of the run
(`1.3.6.1.4.1.57264.1.13`, else `.1.3`), and it must start with the
prefix (7 to 40 lowercase hex digits). Give the last part of the tag
(`podos-DATE-SHORT`). A pin of the SHA-256 of one of its files (for example
a manifest `TARGET-artifact.json`) against
`checked.verified.sums.get(NAME)` also binds the release.

## The command line

`pod-release` is a static musl binary of each release of podcrates:
`pod-release-x86_64-unknown-linux-musl` and
`pod-release-aarch64-unknown-linux-musl`, in its `SHA256SUMS`, and the
image `ghcr.io/podutils/pod-release:TAG`. It reads files only: the caller
downloads them with its own tool. Its help and its manual come from
`pod-manual` (`pod-release man --no-pager`, `man/pod-release.1`).

```sh
# The release: the bundle by the signer, each file that DIR holds, the index.
pod-release verify --repo OWNER/REPO --tag TAG [--workflow release.yml] DIR
# A release workflow that signs on a branch (podos: --branch main).
pod-release verify --repo OWNER/REPO --branch BRANCH [--workflow release.yml] DIR
# The leaf must name a commit that starts with HEX (podos: the end of its tag).
pod-release verify --repo OWNER/REPO --branch BRANCH --commit HEX DIR
pod-release verify --identity URI [--issuer URL] DIR
# Each file of SHA256SUMS must be in DIR.
pod-release verify --repo OWNER/REPO --tag TAG --all DIR
# These files only (an installer), and the index when DIR holds it.
pod-release verify --repo OWNER/REPO --tag TAG DIR FILE...
# A dry run before the signature: each file and the index, no bundle.
pod-release sums [--all] DIR [FILE...]
# The files of an index: NAME TARGET SIZE SHA256, one line for each.
pod-release index [--target TRIPLE] release-index.json
```

`verify` checks in this order and stops at the first failure: the bundle
`SHA256SUMS.sigstore.json` of `SHA256SUMS` by the signer (Sigstore's public
roots, compiled in), the SHA-256 of each file, then `release-index.json`
against `SHA256SUMS`, its schema and the signer (`Index::signed_as`). An
index in DIR that `SHA256SUMS` does not name is refused. On success it
writes `ok NAME` for each file, `missing NAME` for each file of
`SHA256SUMS` that DIR does not hold, and a last line `verified: ...`.

| Exit | Class of `pod_core` | When |
| --- | --- | --- |
| 0 | | each check holds |
| 64 | `Usage` | a usage error of the command line |
| 66 | `NotFound` | `SHA256SUMS`, its bundle, a named file, or a file with `--all`, is not in DIR |
| 69 | `Unavailable` | a file is there and cannot be read |
| 77 | `Refused` | the signature, the signer, a SHA-256 or the index |

A failure writes one line on the error output: `pod-release: CLASS: WHY`.

The release dry run of a product (PodUtils/podrunner@T-562):

```sh
curl -fsSLO "https://github.com/PodUtils/podcrates/releases/download/v$V/pod-release-x86_64-unknown-linux-musl"
echo "$PINNED_SHA256  pod-release-x86_64-unknown-linux-musl" | sha256sum -c
chmod +x pod-release-x86_64-unknown-linux-musl
./pod-release-x86_64-unknown-linux-musl sums --all dist
# On the tag, after cosign sign-blob:
./pod-release-x86_64-unknown-linux-musl verify --repo "$GITHUB_REPOSITORY" --tag "$GITHUB_REF_NAME" --all dist
```

An update (feature `fetch`), step by step:

```rust
use pod_release::update::{self, Plan, Source};

let source = Source::github("PodUtils/podssh", "release.yml");
let fetcher = pod_release::fetch::Fetcher::new(client); // the consumer's pod_proxy::Client
let (newest, _from) = update::newest(&fetcher, &source, &current).await?.ok_or(..)?;
if update::plan(&newest, &current, false, false, false) == Plan::Install {
    let signed = update::signed(&fetcher, &source, &newest).await?;
    let asset = pod_release::version::asset("podssh", &pod_release::version::release_target(TARGET));
    let bytes = update::binary(&fetcher, &source, &signed, &asset).await?;
    let replaced = update::install(&exe, &bytes, "podssh", &newest, pod_release::trial::LIMIT)?;
}
```

## API

- `sigstore::verify(bundle, artifact, identity)`, `verify_with(.., roots)`:
  the keyless cosign bundle (`application/vnd.dev.sigstore.bundle*`) of
  a file, with no network: the digest, the signature of the leaf, an
  entry of a log of the roots (Rekor v1 or v2) with each proof that it
  holds (Rekor's signed entry timestamp over the canonical entry; the
  inclusion proof of RFC 6962 with its checkpoint, a signed note of the
  log), each RFC 3161 timestamp by the timestamp authority of the roots,
  the chain of the leaf to Fulcio's root at each time that the bundle
  proves, code signing, the URI and the OIDC issuer of the leaf
  (`Identity`), and the entry's body (`hashedrekord` 0.0.1 or 0.0.2)
  against the file, the signature and the leaf. A bundle needs the
  promise or the proof, and a time: the promise's or a timestamp's (call
  C820). Gives `Logged { time, index }`.
- `sigstore::verify_any(bundle, artifact, &[identity], roots) -> (Logged,
  place)`: the same check for the first identity of the list that the
  leaf names, each compared whole. A refusal is `Unverified::Chain` (the
  chain to Fulcio's root: newer roots can be the cause),
  `Unverified::Identity` (another signer) or `Unverified::Bundle` (any
  other part).
- `Identity { uri, issuer, commit }`, `Identity::github(repo, workflow,
  tag)`, `Identity::github_branch(repo, workflow, branch)` (the workflow
  at `refs/heads/BRANCH`), `Identity::github_ref(repo, workflow,
  git_ref)`, `Identity::at_commit(prefix)` (the leaf must name a commit
  that starts with the prefix; `sigstore::commit_prefix(text)`: 7 to 40
  lowercase hex digits; call C1291).
- `Roots { fulcio, logs, tsa }`, `Roots::sigstore()`: the Fulcio chain,
  the logs (`Log { name, key }`: `rekor.sigstore.dev` and the shard
  `log2025-1.rekor.sigstore.dev` of Rekor v2) and the chain of the
  timestamp authority of Sigstore's public instance, compiled in from its
  trusted root (sigstore/root-signing, `targets/trusted_root.json`, at
  the commit that `SOURCES` names); `Roots::from_pem(fulcio, &[(name,
  key)], tsa)`; `Log::id()` (the log id of a bundle).
- `Sums::parse`, `Sums::get(name)`, `Sums::check(name, bytes)`,
  `Sums::names()`: `SHA256SUMS`; a name has its SHA-256 only when one line
  names it, with 64 hex digits.
- `verify_release(sums, bundle, identity, roots) -> Verified`;
  `Verified::check(name, bytes)`, `Verified::index(text)`;
  `verify::verify_dir(dir, identity, roots) -> Checked`;
  `verify::verify_files(dir, identity, roots, Which) -> Checked` (`Which`:
  `Present`, `All`, `Named(names)`); `verify::check_files(dir, &sums,
  Which) -> Found` (no signature: the check of a dry run);
  `verify::read_file(path)` (a missing file is `Error::NotFound`).
- `index::Index`, `index::read(text)`, `Index::check()`,
  `Index::agrees(&sums)`, `Index::signed_as(&identity)` (the signature,
  the signer, and for GitHub the project and the tag), `Index::to_text()`; `index::schema::schema()`
  (feature `schema`).
- `version::Version` (semver order), `version::valid_tag`,
  `version::tags_of_api`, `version::tags_of_atom`, `version::newest`,
  `version::release_target`, `version::asset`.
- `trial::check(file, &Expect { program, version, limit })`: `--version`
  once, stdin empty, within the limit; its first line `PROGRAM VERSION`.
- `replace::replace(exe, bytes, trial) -> Replaced { said, prev }`;
  `replace::running()`, `replace::shown()`, `replace::remove_aside(exe)`.
- `keep::prev_of(exe)`, `keep::rollback(exe, expect) -> RolledBack`,
  `keep::fallback(exe, expect)`.
- `fetch::Fetcher` (feature `fetch`): a GET through the caller's
  `pod_proxy::Client`, HTTPS only, 5 redirects, a bound of size and time;
  a 404 is `Error::NotFound`; no message holds the query of a URL.
- `update::Source`, `update::newest`, `update::plan`, `update::signed`,
  `update::binary`, `update::install` (feature `fetch`).
- `update::Source::former` (a list of `update::Former { repo, last }`,
  empty for `Source::github`): the former names of the repository. For a
  tag at or before `last`, in the order of semver, the release workflow
  of `repo` (the workflow of the `Source`) also signs; the files still
  come from the current repository. A tag that does not parse, or that has
  `+BUILD`, never takes a former signer. `Source::identities(tag)`: the
  current identity first, then each former one. `update::refused(&e,
  &source, tag)`: the words of a bundle that did not verify; only a chain
  that failed gives the hint of newer roots ("If Sigstore changed its
  roots, download the release by hand: URL"), and another signer is "SHA256SUMS
  of TAG is signed by a signer that this program does not accept: WHY".
- `tool` (feature `fetch`): the pinned fetch of a static tool that a
  project runs (T-977, PodUtils/podvm#604). See "A pinned tool".
- `cli` (feature `cli`): the exit codes `EXIT_*`, `cli::code(&Error)`,
  `cli::line(&Error)`, `cli::facts()`, `cli::manual(clap::Command)`.

## A pinned tool

`tool::fetch(&fetcher, &tool, store, &limits)` gives the directory of the
members of a static tool for the architecture of the host
(`std::env::consts::ARCH`); `tool::fetch_arch` takes the architecture.
The caller pins each part and gives the store (its own directory):

```rust
use pod_release::tool::{self, Asset, Limits, Pack, Tool};

let runsc = Tool::new("gvisor", "20261102.0").asset(
    Asset::archive("x86_64", URL_X86_64, ARCHIVE_SHA256, 75332313, Pack::TarBz2)
        .member("runsc", RUNSC_SHA256)
        .member("gvisor-bin/gvisor_sentry", SENTRY_SHA256)
        // Optional: tried after the first URL. Each release of podcrates from
        // v0.88.0 carries the archive (the endpoints mirror-ARCH of the
        // service gvisor-release of pod-services).
        .mirror("https://github.com/PodUtils/podcrates/releases/download/v0.88.0/gvisor-20261102.0-x86_64.tar.bz2"),
);
let fetcher = pod_release::fetch::Fetcher::new(client); // the consumer's pod_proxy::Client
let installed = tool::fetch(&fetcher, &runsc, &store.join("tools"), &Limits::default()).await?;
let program = installed.path("runsc");
// In a later run, with no fetch: installed.verify()? before the exec.
```

- `Tool { name, version, assets }`, `Tool::of_arch(arch)` (the assets
  of an architecture, in their order), `Tool::dir_in(store, arch)` (the
  path `store/NAME/VERSION-SHA16` that a fetch makes for the architecture,
  `None` with no asset for it; a path only), `Tool::check()` (the form of each
  pin, before a request); `Asset { arch, urls, sha256, bytes, pack,
  members }`, `Asset::file(arch, url, sha256, bytes)` (the asset is its
  one member, named by the last part of the URL), `Asset::archive(..,
  pack)`, `Asset::member(path, sha256)`, `Asset::mirror(url)`; `Pack`:
  `File`, `TarGz`, `TarXz`, `TarBz2`.
- `tool::fetch_from(&fetcher, &tool, arch, store, &limits, &source)`: a
  `Source` of the caller gives the bytes of the asset before its URLs (an
  authenticated route such as `gh release download`, or a local file). A
  closure `Fn(&Asset, &Path) -> Result<bool, String> + Sync` is a
  `Source`. It writes the bytes into the new file `into` and gives
  `Ok(true)`; the fetch checks them as the bytes of a URL (a regular
  file, the pinned length, the pinned SHA-256) and unpacks them, with no
  request. Other bytes end the fetch with `Refused`, and no URL is tried
  (call C1230). `Ok(false)` (no bytes) or `Err(why)` (the source failed)
  hands over to the URLs; when they fail too, the line names `why` first.
  A cached directory asks the source for nothing. The call is blocking.
- A tool of several files (a kernel, an initramfs and a root archive):
  one `Asset` for each file, all of one architecture. Each asset goes,
  in its order, into the one new directory under the one lock; the
  directory takes its name only after the last member is checked, so a
  bad digest of a later file leaves no directory and no earlier file.
  `Tool::check()` refuses the same SHA-256 twice and a member name twice
  in the directory of one architecture. The directory of one asset is
  `VERSION-SHA16` of the asset; of several, `VERSION-SHA16` of the
  SHA-256 of their pins (each SHA-256 and a line feed, in their order;
  call C1231).
- `Limits { head, idle, lock, unpacked }`: the request and its head (60
  s), the wait for the next bytes (120 s), the wait for the lock of another
  caller (900 s), the bytes out of a decoder (4 GiB).
- `Installed { dir, how }`, `Installed::path(member)`,
  `Installed::verify()`; `How`: `Cached`, `Fetched`, `Repaired(why)` (a
  cached member failed its check and the tool was fetched again).

The store holds `NAME/VERSION-SHA16/` (the first 16 digits of the SHA-256
of the asset) with the members at their paths, and `NAME/.lock`. A cached
directory whose members hold their SHA-256 sends no request. Else, under
the lock, for each asset in its order: the asset streams into
`NAME/.VERSION-SHA16.part` (the SHA16 of that asset), bounded by its
pinned length; its SHA-256 is checked before a byte is unpacked; each
pinned member (a regular file of the archive, nothing else) goes into
`NAME/.VERSION-SHA16.new` with mode 0600, and gets mode 0755 after the
check of its SHA-256. After the last asset, one rename gives the directory
its name. A break of
the transfer keeps the partial file: the next URL, or the next call,
resumes it with `Range: bytes=N-` and hashes its old bytes first. A `206`
must give the bytes from N to the pinned length, else it is refused; a
`200` or a `416` starts again. Another failure removes the partial file and
the new directory. The file work is blocking.

Each failure is one line, `NAME VERSION: WHY`, with no query of a URL:
`Unavailable` (no network, the proxy, an HTTP status, a transfer that
stopped), `NotFound` (HTTP 404 at each URL), `Refused` (a length or a
SHA-256 that is not the pin, an archive that does not decode, a member
that is missing or not a regular file), `CantWrite` (the store, a full
disk), `Config` (a pin, no asset for the architecture, a URL that is not
`https://`). With more than one URL, the line names the failure of each,
in order.

## The manifest of a podos target

`manifest` reads `TARGET-artifact.json` of a release of podos (schema
`podos-artifact-1` or `podos-artifact-2`; `kernels/README.md` of podos, "The manifest of each
Linux target"), and `NAME-ARCH-artifact.json` of a hypervisor or an
emulator of podos (the same schema; `hypervisors/README.md` of podos,
"Manifests"), and checks each of its files:

```rust
use pod_release::manifest::{self, Role};

let checked = verify_dir(dir, &Identity::github_branch("PodUtils/podos", "release.yml", "main"), &Roots::sigstore())?;
// The pin: the line of the signed SHA256SUMS, or the SHA-256 of the notes of the release.
let pin = checked.verified.sums.get("tcg-arm64-artifact.json").map_err(Error::Refused)?;
let m = manifest::load(&dir.join("tcg-arm64-artifact.json"), &pin)?;
let kernel = m.of_role(Role::Kernel).next().ok_or(..)?;
// The checked file, at its start: the launcher does not open the path again.
let opened = m.open(dir, &kernel.asset)?;
// Or a checked copy in a private directory of the launcher.
let staged = m.stage(dir, &kernel.asset, &state.join("kernels"))?;
```

- `manifest::read(bytes, &pin)`: the SHA-256 of the bytes must be the pin
  of the caller, before a byte is parsed; `manifest::load(path, &pin)`
  reads at most `MOST` (1 MiB), with no link.
- `Manifest { schema, target, description, release, arch, version,
  files, linking, vcpus_max, tuning, uml, upstream, commit, build_flags }`,
  `Entry { role, asset, size, sha256, members }`, `Role` (of a kernel:
  `kernel`, `kernel_elf`, `kconfig`, `package`, `library`, `headers`; of a
  build: `binary`, `data`, `components`, `linked`, `source`; of both:
  `buildinfo`), `Linking` (`static`, `none`), `Tuning`, `Uml`. A field, a
  role or a linking that the reader does not know is refused (call C1195).
- Version 2 declares the kind. A kernel gives its boot modes in
  `boot_requirements.modes`. Each mode has its own CPU limit and command line.
  `library` and `wasm_bundle` are distinct kinds.
- In version 1, `Manifest::kind()` gives `Kind::Build` when the manifest has a `version`
  (a hypervisor or an emulator: `release` is the podos tag, `arch` the
  host architecture), else `Kind::Kernel` (`release` is `uname -r`, `arch`
  the kernel `ARCH`). `Manifest::check`: the schema id, a target and an
  arch that are names, each asset a plain file name that does not start
  with `.` (no `/`, no `..`), no asset twice, each SHA-256 of 64 lowercase
  hex digits, and a role of the kind. A kernel: at least one CPU, a
  tuning, no field of a build. A build: linking `static`, no `vcpus_max`,
  `tuning` or `uml`, and `upstream` (`https://`), `commit` (40 lowercase
  hex digits) and `build_flags` all three or none. `members`: on each file
  of the role `binary` and on no other, not empty, sorted with no name
  twice, each a relative path of plain parts after one `./` (call C1290).
- Image and set (T-3001): `"kind": "image"` or `"kind": "set"` (in version 1 a kernel
  and a build have no `kind`; `Manifest::kind()` gives `Kind::Image` or
  `Kind::Set`). The roles `oci_archive`, `erofs`, `ext4_zst`, `packages`
  and `rung` are roles of an image (`buildinfo` too); `kernel`, `erofs` and
  `ext4_zst` are roles of a set. An image: arch `amd64` or `arm64`,
  linking `none`, `trust` (`trusted_host`, `untrusted_sandbox`), `oci`
  (`manifest_digest` `sha256:` and 64 hex digits, `reference`),
  `erofs_algorithms`, `rungs`, one file of each role but `rung`, and one
  `TARGET-ARCH-RUNG.json` or `.txt` file of the role `rung` for each rung.
  A set: target `set-ARCH`, `set_digest` (`manifest::set_digest`: the
  SHA-256 of the canonical JSON of the sorted `{"asset","sha256"}` of the
  files; the check refuses another value), `kernels` (a table from a kernel
  file to `erofs_decoders`, `ikconfig` and `target`), and `tuples` (each
  pair `profile`, `rung`, `kernel`, `format`, `init`, `console`, `trust`,
  `status`). A `qualified` pair has `proof`, `evidence`, `cmdline`,
  `kernel_asset` and `image_asset` of the files of the set; another status
  has a `reason`. `Manifest::qualified()`, `Manifest::pairs(profile, rung)`,
  `Manifest::set_pinned(digest)` (the digest that the caller pinned) and
  `Manifest::agrees_with(image)` (the files, the trust and the evidence of
  the pairs of that image). The digest covers the files; the pin of the
  manifest covers the pairs.
- `Manifest::file(asset)`, `Manifest::of_role(role)`.
- `Manifest::open(dir, asset) -> Opened { entry, file }`: the file opened
  with no link (`O_NOFOLLOW`) and with no wait for a FIFO, a regular file
  of the size of the manifest, and a SHA-256 that streams over at most the
  size and one byte more; the descriptor is at the start of the file. A
  process that can write the file can still change it after the check.
- `Manifest::stage(dir, asset, into) -> Staged { entry, path, file }`: the
  same check while the file is copied into `into`, which becomes a private
  directory of this user (mode 0700); the copy is `.ASSET.part` (mode
  0600) until its check holds, then `ASSET`, with mode 0500 for a static
  program (role `kernel`, linking `static`: UML) and 0400 for another
  file. A failure leaves no copy.

Failures: `Refused` (the pin, a rule, a link, a file that is not regular,
a size, a SHA-256, an asset that the manifest does not name), `NotFound`
(no such file), `Unavailable` (a read), `CantWrite` (the copy).

## The release index

`release-index.json`, schema `schemas/release-index.v1.schema.json`
(generated from `index::Index` by a test):

| Field | What |
| --- | --- |
| `schema` | 1 |
| `project` | `OWNER/REPO` |
| `version` | the tag |
| `date` | `YYYY-MM-DDTHH:MM:SSZ` |
| `commit` | the commit of the tag (optional) |
| `signature` | `sums` (`SHA256SUMS`), `bundle` (`SHA256SUMS.sigstore.json`), `identity` (the URI of the leaf), `issuer` |
| `files` | each file: `name`, `sha256`, `size`, `target` (optional) |
| `sbom` | a file of `files`, or an `https://` URL (optional) |
| `acceptance` | a file of `files`, or an `https://` URL (optional; T-105 writes it) |

CI writes the index before `SHA256SUMS`, and `SHA256SUMS` holds its line:
the one signature of `SHA256SUMS` signs the index too. A verifier checks
the bundle first, then the index against `SHA256SUMS`
(`Verified::index`). A reader refuses a field that it does not know
(`additionalProperties: false`, as each schema of `schemas/`).

```sh
python3 -I scripts/release-index.py --project OWNER/REPO --version "v$V" \
    --dir dist --date "$SOURCE_DATE_EPOCH" --commit "$(git rev-parse HEAD)" \
    --out dist/release-index.json FILE...
```

## Features

| Feature | What |
| --- | --- |
| (none) | the verifier, the index, the versions, the trial, the replace and the kept binary; no tokio |
| `fetch` | `fetch`, `update` and `tool`: the files of a release and a pinned tool through `pod_proxy::Client`; the decoders of gzip, xz and bzip2 in Rust |
| `schema` | `index::schema`: the JSON Schema of the index (schemars); no binary turns it on |
| `cli` | the binary `pod-release`: clap, and its help and manual from `pod-manual` |

## Settings

The crate reads no environment variable. The consumer gives: the
repository and the release workflow (`Source`, `Identity`; the ruling
"Services: what stays"), the roots (`Roots`), the HTTPS client with its
proxy and its trust (`pod_proxy::Client`), the program name and the
version of the trial (`Expect`), the path of the binary (`replace::running`
gives the running one).

## Failures

`Error`: `Unavailable`, `NotFound` (also a file that a check of a
directory needs and does not find), `Refused` (a signature, an identity, a
SHA-256, an index, a trial run), `CantWrite` (the binary is as it was),
`Config`.
`Error::class()` gives the `pod_core::Class`: `CantWrite` is `CantCreate`
(73, `EX_CANTCREAT`).

## Parity

| Capability | podssh | podnet | Here |
| --- | --- | --- | --- |
| Rekor's signed entry timestamp and the entry's body | yes | no | yes (podssh) |
| The inclusion proof and its signed checkpoint; Rekor v2 | no | no | yes |
| The RFC 3161 timestamp | no | no | yes |
| The chain to Fulcio at the time of the entry | yes | yes (webpki) | yes (podssh, pure Rust), at each proven time |
| Identity and issuer as a setting | repo and tag | repo and tag | the URI and the issuer |
| Canonical JSON of the promise with `preserve_order` in the binary | no | n/a | yes |
| One valid line of a name in `SHA256SUMS` | first line | exactly one | exactly one (podnet) |
| The file checked again after its trial run | no | yes (issue 236) | yes (podnet) |
| No write of others and no set-user-ID on the new file | copies the mode | 0755 | the old mode, masked by 0755 |
| A random temporary name, Windows `.exe`, the rename aside on Windows | yes | no | yes (podssh) |
| The kept binary checked by a trial before a rollback | yes | yes | yes, and checked again after it (podnet) |
| The kept binary has no write of others | no | no | yes: a copy in place of the hard link, when others can write the file; a kept file that others can write is refused before it runs, with the way out |
| A tag form for URLs (no `/`, `%`, `..`) | semver only | yes (issue 227) | both |
| The list of releases: the API, else the feed | yes | yes | yes |
| A plan of a pinned tag and of `--force` | in its command | `plan` | `update::plan` (podnet) |
| The fetch through the consumer's proxy and TLS | podssh-ws | podnet `fetch` | `pod_proxy::Client` |

## Adoption map

| Consumer | Old | New |
| --- | --- | --- |
| podssh | `update/sigstore.rs` (`verify_with`, `Identity { repo, tag }`, `Roots`) | `pod_release::sigstore::verify_with`, `Identity::github(repo, "release.yml", tag)`, `Roots` |
| podssh | `update/release.rs` (`Version`, `tags_of_api`, `tags_of_atom`, `newest`) | `pod_release::version` (`tags_of_atom` with no roxmltree) |
| podssh | `update/fetch.rs` (`Fetcher`, `Url`) | `pod_release::fetch::Fetcher::new(pod_proxy::Client)` |
| podssh | `update/replace.rs`, `update/keep.rs`, `update/trial.rs` | `pod_release::replace`, `keep` (`rollback` gives `RolledBack`; the lines of `way_back` stay), `trial` (`Expect { program: "podssh", .. }`) |
| podssh | `update/mod.rs` `sum_for`, the steps of `update` | `Sums`, `update::signed`, `update::binary`, `update::install`; the lines, the flags and the exit codes stay |
| podnet | `src/update.rs` `valid_tag`, `atom_tags`, `newest_in_atom`, `version_order`, `choose`, `plan`, `asset_target` | `pod_release::version::{valid_tag, tags_of_atom, newest, Version}`, `update::plan`, `version::release_target` |
| podnet | `src/update/cosign.rs` `verify_bundle`, `sum_of` | `pod_release::sigstore::verify` (adds the check of Rekor), `Sums::get` |
| podnet | `src/update.rs` `trial`, `install`, `rollback`, `same_file` | `trial::check`, `update::install`, `keep::rollback` |
| podnet | `src/sigstore-fulcio.pem` | `Roots::sigstore()` |

## Tests

```sh
cargo test -p pod-release --all-features
python3 -I scripts/release-index.py --self-test
```

- `sigstore::tests`: the published bundle of podcrates v0.76.0
  (`tests/fixtures/v0.76.0/`) verifies; another tag, repository, workflow
  or issuer, a changed file, a changed signature, promise, body or time,
  a changed byte of each checked value of the bundle, a leaf that Fulcio
  did not sign, other roots: each refused. `sigstore::tests::parts`: the
  bundles of v0.76.0 and v0.77.0 (cosign v3.1.4) with each part removed:
  the promise alone, and the proof with the timestamp (the form of Rekor
  v2), verify; no promise and no timestamp, or no promise and no proof,
  are refused; a changed hash, root, index or size of the proof, a
  changed origin, size, root or signature of the checkpoint, a changed
  time or signature of the timestamp, and another timestamp authority:
  each refused. `sigstore::tests::rekor2`: two bundles of Rekor v2 of
  sigstore-conformance (`rekor2-happy-path`, and
  `rekor2-checkpoint-origin-not-first` with a witness line first) verify
  by the staging trusted root of their test; with no timestamp, no proof,
  a changed hash, body or checkpoint signature, each refused; the
  compiled roots equal Sigstore's public trusted root. The files of
  Sigstore are in `tests/fixtures/sigstore/` with their licence
  (Apache-2.0, `tests/fixtures/sigstore/LICENSE`); `SOURCES` names their
  commits.
- `verify::tests`: the directory of the release verifies; one changed
  byte of `podlab-install.sh`, of `SHA256SUMS` or of the bundle, and each
  other identity, fail. The index of v0.77.0
  (`tests/fixtures/v0.77.0/`) verifies with its signer; another tag,
  repository, issuer, version or bundle name fails `signed_as`.
  `verify::tests::podos`: the release `podos-20261203-ac8389b` of podos
  (`SHA256SUMS`, its bundle, `lkl-artifact.json` and `lkl-BUILDINFO.txt`
  in `tests/fixtures/podos-20261203-ac8389b/`) verifies with the identity
  of its workflow on the branch `main`; one changed byte of each asset, and
  another workflow, branch, repository, tag or issuer, fail. With the
  commit of its tag (`ac8389b`, or all 40 digits) it verifies; the release
  `podos-20261204-30d303b` (`tests/fixtures/podos-20261204-30d303b/`)
  verifies with `30d303b`; the files of each release with the commit of
  the other fail, and a prefix of another form (6 digits, uppercase, not
  hex, 41 digits) is refused.
- `tests/cli.rs`: the binary as a process over the files of v0.76.0 and
  v0.77.0: each release verifies; one changed byte of `podlab-install.sh`,
  `SHA256SUMS`, the bundle and the index, and another tag, repository,
  workflow or issuer, each give 77 and one line; a missing file with
  `--all` or by name gives 66; the podos release with `--branch main`
  verifies, and a changed asset, another workflow or branch, or `--tag`
  gives 77; with `--commit ac8389b` it verifies, `--commit 30d303b` gives
  77, and a commit of another form gives 64; an index that `SHA256SUMS` does not name,
  and an index with a field that the schema does not know (`sums`), give
  77; `index`, the usage errors (64), the help, the version and the manual.
- `pod-release` (the binary's own tests): the checks of `pod-manual`: the
  text rules, the parser, `man/pod-release.1` and `man/llms.txt`, the
  variables, the exit codes and the rules of the flags.
- `update::tests`: a stand-in of GitHub on the loopback serves the release
  (its asset through a redirect to a signed URL); a changed file or sums
  from the server, another workflow, a missing tag; the newest from the
  API, else the feed.
- `replace::tests`, `keep::tests`: the replace, the kept binary, the
  trial, a file swapped after its trial, a rollback and a second rollback.
- `manifest::tests`: the manifest `lkl-artifact.json` of the podos
  release, pinned by its line of the signed `SHA256SUMS`, and its file
  `lkl-BUILDINFO.txt`; a manifest of three files made by the test (each
  opened and staged, with the modes of the copies); a changed byte, a
  longer and a shorter file, a file that grows past its size, a link, a
  FIFO, a changed manifest, a manifest of more than 1 MiB, and a pinned
  manifest with a path with `..` or `/`, an asset twice, another schema,
  an unknown field, an uppercase SHA-256 or no CPU: each refused, and
  `stage` leaves no copy. `manifest::tests::build`: the 12 manifests of
  the builds of the podos release `podos-20261204-30d303b`
  (`tests/fixtures/podos-20261204-30d303b/`, with its `SHA256SUMS` and
  bundle), each pinned by its line of the signed `SHA256SUMS`; an unknown
  role, a role of a kernel, unsorted or repeated members, a member with
  `..`, `/` at its start or an empty part, no members, members on another
  role, a linking that is not `static`, a field of a kernel, a part of the
  upstream fields, a short commit, an `http://` upstream and an unknown
  field are refused; a kernel manifest with a role or a field of a build,
  or with no tuning, is refused.
- `index::tests`: the schema file against the types, the index of the
  script against the schema and `read`, and back to the same bytes.
- The plant `release-no-signature` removes the check of the signature;
  `the_published_bundle_signs_the_published_sums` passes, and the tests of a
  changed signature fail. The plant `release-index-unread` takes the index
  by its line alone, and `release-named-file-missing` takes a named file
  that is not there as missing: `tests/cli.rs` catches each. The plant
  `release-t2062-branch-ignored` makes `Identity::github_branch` ignore its
  branch: `another_signer_of_podos_fails` catches it. The plants
  `release-t2063-manifest-pin-unchecked`, `release-t2063-manifest-sha-unchecked`,
  `release-t2063-manifest-no-limit` and `release-t2063-manifest-path-unchecked`
  remove the check of the pin, of the SHA-256 of a file, of the size, and
  of the name of an asset: `manifest::tests` catches each. The plants
  `release-t2279-manifest-role-any` (a role that the reader does not
  know) and `release-t2279-manifest-members-unchecked` (no check of the
  order and the paths of `members`): `manifest::tests::build` catches
  each. The plant `release-t2260-commit-ignored` (the identity ignores
  its commit): `the_commit_of_the_tag_binds_a_podos_release` catches it.

## Sources

`SOURCES` lists each file of podssh at `5975bb0` and of podnet at
`613a94b`.
