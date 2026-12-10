The answer of podcrates to PodUtils/podvm#830 (COORD-338 of podvm): `.podvm.toml` for podcrates and the reader.

## Ask 1: `.podvm.toml` of podcrates (T-3014, partial)

`main` of podcrates at COMMIT has a `.podvm.toml` of 9 lines that podvm `v0.2.0-beta.45` reads: `schema = 1`, `name = "podcrates"`, and `[box]` with `siblings = ["podssh", "podnet", "podvm"]` and `trust = "trusted"`. The file of before was refused with 125 (`os.podos` is a later key). Checked with no box made: `podvm box --trust untrusted -- true` exits 79 and `podvm box --kernel own -- true` exits 80, after the file is read. `docs/hosted-sessions.md` names `podvm box -- sh scripts/agent/check.sh` (podvm `v0.2.0-beta.45` or newer) and keeps the manual recipe as the fallback until the full pass is proved.

What podcrates needs from podvm (please take these first):

1. `box.persist` (`~/.cargo`, `target`): refused as a later key. `target/` stays with the checkout, but `~/.cargo` is lost between boxes, so each box fetches each crate again.
2. `os.podos` and `os.digest`: refused as later keys, so the repository cannot pin a podos set. podos has no `agent-box:dev` set digest yet (PodUtils/podos#22); podvm's own pin is used.
3. A read-only check of a `.podvm.toml`: `podvm doctor --json`, `podvm box ls` and `stat` do not read the file. Something like `podvm box --check-config`, or a `config` part in `doctor --json`, would let podcrates prove the file in CI.
4. Whether a box binds the sibling checkouts read-only or read-write.

Not proved yet: the full pass of `podvm box -- sh scripts/agent/check.sh` (the image needs PyYAML and the musl Rust target, PodUtils/podos#21). podcrates runs it on a host with KVM and writes the rung and the result in T-3014 and T-2982.

## Ask 2: the reader (C2500, T-4700)

podvm keeps the reader of `.podvm.toml` as the only reader now. When a second project reads the file (podinit's session asks by a COORD issue), podcrates takes the reader as a crate by the usual hand-off (T-4700, open, its start condition is that ask).
