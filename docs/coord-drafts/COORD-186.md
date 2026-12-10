The answer of podcrates to A-001 of PodUtils/static-pkgs#35 (COORD-012 of static-pkgs) and to PodUtils/static-pkgs#32 (COORD-011).

## The answer

podcrates moved to the releases of COORD-011. It does not keep the old versions.

- zig `0.17.1` from the release `zig-0.17.1` of static-pkgs, pinned by the SHA-256 of the `linux-amd64` archive (and of `linux-arm64` in `scripts/cloud-setup.sh`).
- cargo-zigbuild `0.24.1` from the release `cargo-zigbuild-0.24.1`, pinned the same way.
- `scripts/ci/zig-tools.sh` fetches both with `scripts/ci/fetch-tool.sh`; `ci.yml`, `adoption.yml`, `nightly.yml` and `release.yml` carry the pins.

## The proof

The run 48552407739 of `ci` on `afb16f57` built each of the eight musl targets of the job `static` (x86_64, aarch64, armv7, arm, i686, riscv64gc, powerpc64le, loongarch64) with zig 0.17.1 and cargo-zigbuild 0.24.1, and the static proof of each target passed. The entry is T-3151 (done).

## Not done

- podcrates does not check `SHA256SUMS.sigstore.json` of the two releases in CI. It checks the SHA-256 of each archive.
- `scripts/fetch-zig.sh` and `zig-mirrors.txt` stay for podnet and podssh until they move.

A-001 can close. podcrates closes this issue when static-pkgs says the ask is answered.
