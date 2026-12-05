#!/bin/sh
# SPDX-License-Identifier: 0BSD
# The file part of the installer core (docs/install.md): the signature and
# the safe unpack of an offline bundle, and the check of a secret file. An
# installer includes it after core-net.sh; scripts/install/pins.py puts it
# inline for a release.
# shellcheck disable=SC2154 # core.sh and core-net.sh set each inst_ variable.

# The directory of the signed files of --offline: the directory itself, or
# the directory of the .tar.gz (the release publishes SHA256SUMS and
# SHA256SUMS.sigstore.json next to the bundle; SHA256SUMS holds a line of
# the bundle, so the bundle cannot hold them).
inst_offline_dir() {
    if [ -d "$inst_offline" ]; then
        printf '%s' "$inst_offline"
    else
        case $inst_offline in */*) printf '%s' "${inst_offline%/*}" ;; *) printf . ;; esac
    fi
}

# inst_offline_signature [dry]: where cosign is there, the signature of
# SHA256SUMS next to the bundle, each pin against it, and the SHA-256 of
# the .tar.gz against its line, before tar reads a byte of it.
inst_offline_signature() {
    inst_detect_cosign
    if [ -z "$inst_cosign" ]; then
        inst_say "$inst_cosign_why: the signature of SHA256SUMS is not checked; the pins of this installer check each file of the bundle"
        return 0
    fi
    inst_d=$(inst_offline_dir)
    if [ "${1:-}" = dry ]; then
        inst_say "dry run: $inst_d/SHA256SUMS and its signature, checked with $inst_cosign for $(inst_signer), then the bundle against it"
        return 0
    fi
    for inst_f in SHA256SUMS SHA256SUMS.sigstore.json; do
        [ -f "$inst_d/$inst_f" ] ||
            inst_die "$inst_d/$inst_f: no such file; no file was changed. With cosign there, the signature of the bundle is necessary: put SHA256SUMS and SHA256SUMS.sigstore.json of the release next to the bundle, or give ${INST_ENV}_COSIGN=none to install with the pins of this installer alone"
    done
    inst_sig_verify "$inst_d/SHA256SUMS" "$inst_d/SHA256SUMS.sigstore.json"
    if [ -f "$inst_offline" ]; then
        inst_v=$(inst_sumline "${inst_offline##*/}" "$inst_d/SHA256SUMS")
        [ -n "$inst_v" ] ||
            inst_die "${inst_offline##*/}: the signed SHA256SUMS has no line for it: give the bundle with its name of the release; no file was changed"
        [ "$(inst_sha256 "$inst_offline")" = "$inst_v" ] ||
            inst_die "$inst_offline: the SHA-256 does not agree with the signed SHA256SUMS: the bundle is wrong or partial; no file was changed"
    fi
    inst_say "the signature of SHA256SUMS: ok ($inst_cosign, $(inst_signer)); the bundle agrees with it"
}

# The member of ASSET in the list of names FILE: ASSET or TOP/ASSET, once,
# with a TOP of the characters of a file name. Else empty.
inst_member() {
    awk -v a="$1" '
        { n = $0; sub(/^\.\//, "", n) }
        n == a || (n ~ /^[A-Za-z0-9_+-][A-Za-z0-9._+-]*\/[^\/]+$/ && n !~ /^\.\.?\// && substr(n, index(n, "/") + 1) == a) { c++; m = $0 }
        END { if (c == 1) print m }' "$2"
}

# Whether the line of MEMBER in the long list FILE (tar -tv) is a plain
# file: one line that ends with the name, of the type "-". The line of a
# link ends with its target.
inst_plain() {
    awk -v m="$1" '
        length($0) > length(m) && substr($0, length($0) - length(m)) == " " m { c++; t = substr($0, 1, 1) }
        END { exit !(c == 1 && t == "-") }' "$2"
}

# The bundle of --offline, unpacked into the prefix once: a directory as it
# is; of a .tar.gz only the files of the plan, each a plain file under a
# safe name (a link or a name with ".." could write outside the prefix).
# tar -o takes no owner from the bundle.
inst_bundle() {
    [ -z "${inst_bdir:-}" ] || return 0
    [ ! -d "$inst_offline" ] || { inst_bdir=$inst_offline && return 0; }
    [ -f "$inst_offline" ] || inst_die "$inst_offline: no such file: give --offline FILE with the bundle of a release"
    { inst_have gzip && inst_have tar; } || inst_die "no gzip or no tar: install them, or give --offline DIR with an unpacked bundle"
    inst_v=$(gzip -dc < "$inst_offline" 2> /dev/null | wc -c | tr -d ' ')
    inst_check_space $((inst_v / 1024 + inst_need))
    if ! { gzip -dc < "$inst_offline" | tar -tf - > "$inst_tmp.names"; } 2> /dev/null ||
        ! { gzip -dc < "$inst_offline" | tar -tvf - > "$inst_tmp.long"; } 2> /dev/null; then
        inst_die "$inst_offline: not a bundle (.tar.gz): the list failed"
    fi
    inst_members=''
    while read -r _ inst_ba inst_bs; do
        [ "$inst_bs" = get ] || continue
        inst_bm=$(inst_member "$inst_ba" "$inst_tmp.names")
        [ -n "$inst_bm" ] || inst_die "$inst_ba: not in the bundle $inst_offline once, under a safe name; no file was changed"
        inst_plain "$inst_bm" "$inst_tmp.long" ||
            inst_die "$inst_ba: not a plain file in the bundle $inst_offline (a link or another type); no file was changed"
        inst_members="$inst_members $inst_bm"
    done << EOF
$inst_plan_text
EOF
    mkdir "$inst_tmp.bundle" || inst_die "cannot make $inst_tmp.bundle"
    # shellcheck disable=SC2086 # each member is one word of a safe name.
    gzip -dc < "$inst_offline" | (cd "$inst_tmp.bundle" && tar -xof - $inst_members) ||
        inst_die "$inst_offline: not a bundle (.tar.gz): the unpack failed"
    inst_bdir=$inst_tmp.bundle
}

# inst_secret_ok FILE: 0 when FILE is a plain file of this user that no
# other user can read, write or run (mode & 077 is 0, no ACL), and not a
# symbolic link. Else 1, with the reason in inst_why. A hook (inst_setup)
# calls it before it reads or writes a credential.
# shellcheck disable=SC2034 # the caller reads inst_why.
inst_secret_ok() {
    if [ -L "$1" ]; then
        inst_why="$1 is a symbolic link: give the file itself"
        return 1
    fi
    [ -f "$1" ] || { inst_why="$1 is not a file"; return 1; }
    # POSIX has no stat: ls -ln gives the mode and the user id.
    # shellcheck disable=SC2012 # one name, given by the caller.
    inst_v=$(ls -ln -- "$1" 2> /dev/null | awk 'NR == 1 { print $1, $3 }')
    inst_m=${inst_v%% *} inst_u=${inst_v#* }
    case $inst_m in
        ??????????+) inst_why="$1 has an ACL: remove it (setfacl -b) and run chmod 600 on it"; return 1 ;;
    esac
    case $inst_m in
        -???------ | -???------[.@]) ;;
        *) inst_why="$1 has the mode $inst_m: another user can read or write it; run chmod 600 on it"; return 1 ;;
    esac
    [ "$inst_u" = "$(id -u)" ] || { inst_why="$1 is owned by the user id $inst_u, not by this user ($(id -u))"; return 1; }
    return 0
}
