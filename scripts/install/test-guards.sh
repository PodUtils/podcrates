#!/bin/sh
# SPDX-License-Identifier: 0BSD
# The cases of the guards of scripts/install/test.sh, which includes this
# file and gives its functions and variables: whole (a cut stream runs
# nothing), tamper (a changed byte fails before the file runs), bundle (the
# signature and the safe unpack of an offline bundle) and secret (the
# check of a secret file).
# shellcheck disable=SC2154,SC2034 # test.sh sets and reads each variable.
# shellcheck disable=SC2016 # the scripts that the test writes expand at their own run.

# A stream of the installer cut at each byte before its last line: sh runs
# no command, so no prefix, no file of HOME and no download. Four workers
# share the cuts; each one has its own prefix and HOME, and no exec but
# head and the shell for each cut.
c_whole() {
    [ "$(tail -n 1 "$installer")" = '}' ] || fail "the last line of the stamped installer is not }"
    sed -n 2,3p "$installer" | grep -q -x '{' || fail "the stamped installer is not one brace group"
    size=$(wc -c < "$installer" | tr -d ' ')
    last=$((size - 2))
    sh_=dash
    command -v dash > /dev/null 2>&1 || sh_='sh'
    cat > "$work/cuts.sh" << 'END'
f=$1 i=$2 last=$3 p=$4 sh_=$5
while [ "$i" -le "$last" ]; do
    head -c "$i" "$f" | $sh_ -s -- --prefix "$p" > /dev/null 2>&1
    [ ! -e "$p" ] || { echo "$i"; exit 1; }
    for x in "$HOME"/* "$HOME"/.[!.]*; do [ ! -e "$x" ] || { echo "$i"; exit 1; }; done
    i=$((i + 4))
done
END
    g=$(gets /good/)
    w='0 1 2 3' wp=''
    for k in $w; do
        mkdir -p "$work/home-whole$k"
        # shellcheck disable=SC2086 # osenv is a list of words.
        env -i $osenv PATH="$PATH" HOME="$work/home-whole$k" PODLAB_MIRROR="$mirror" \
            "$sh_" "$work/cuts.sh" "$installer" "$k" "$last" "$work/p-whole$k" "$sh_" > "$work/cuts.$k" 2>&1 &
        wp="$wp $!"
    done
    bad=''
    for q in $wp; do wait "$q" || bad=1; done
    if [ -n "$bad" ]; then
        i=$(cat "$work"/cuts.? | sort -n | head -n 1)
        head -c "$i" "$installer" | tail -n 2 > "$work/out"
        fail "a stream cut at byte $i of $size ran a part of the installer (the last lines are below)"
    fi
    [ "$(gets /good/)" = "$g" ] || fail "a cut stream downloaded a file"
    # The whole stream installs, through a pipe as curl | sh.
    p=$work/p-whole
    # shellcheck disable=SC2086 # osenv is a list of words.
    env -i $osenv PATH="$PATH" HOME="$work/home" PODLAB_MIRROR="$mirror" "$sh_" -s -- --prefix "$p" < "$installer" > "$work/out" 2>&1 ||
        fail "the whole stream through a pipe"
    [ "$(sum "$p/$bin")" = "$(sum "$work/m/good/$asset")" ] || fail "the whole stream did not install"
    ok "whole: a stream cut at each of $((last + 1)) bytes before the last line runs nothing ($sh_); the whole stream installs"
}

# An asset that marks each run of it.
marked() { # FILE
    printf '#!/bin/sh\n: > "%s"\ncase ${1:-} in\n--version) echo "podlab %s" ;;\nlist) echo profiles ;;\n*) exit 2 ;;\nesac\n' \
        "$work/ran" "$version" > "$1"
    head -c 65536 /dev/zero | tr '\0' '#' >> "$1"
    chmod 0755 "$1"
}

# One changed byte of the asset, with the same size: the SHA-256 refuses it
# before the file runs (the pin check comes before the run of --version).
c_tamper() {
    m=$work/m
    mkdir -p "$m/tamper" "$m/tamper-bad"
    marked "$m/tamper/$asset"
    python3 -I "$here/pins.py" sums "$m/tamper" "$asset" > /dev/null || fail "pins.py sums"
    python3 -I "$here/pins.py" stamp "$here/podlab.sh" --version "$version" --assets "$m/tamper" \
        --out "$work/tamper.sh" > /dev/null || fail "pins.py stamp"
    # The byte 1000 is in the padding: the changed file still runs.
    python3 -I -c 'import sys
d = bytearray(open(sys.argv[1], "rb").read())
d[1000] ^= 0x01
open(sys.argv[2], "wb").write(d)' "$m/tamper/$asset" "$m/tamper-bad/$asset"
    chmod 0755 "$m/tamper-bad/$asset"
    "$m/tamper-bad/$asset" --version > /dev/null && [ -e "$work/ran" ] || fail "the changed asset does not run"
    rm -f "$work/ran"
    inst=$work/tamper.sh mirror=http://127.0.0.1:$port/tamper-bad
    run sh "$work/p-tamper" && fail "a binary with one changed byte installs"
    reset
    [ ! -e "$work/ran" ] || fail "a binary with one changed byte ran before its check"
    expect "error: $asset: the SHA-256 is [0-9a-f]{64}, not the pin" "the error names the file"
    [ ! -e "$work/p-tamper/$bin" ] || fail "a binary with one changed byte is in place"
    [ "$(temps "$work/p-tamper")" = 0 ] || fail "a temporary file stayed"
    # The file that agrees with its pin runs once, before its move.
    inst=$work/tamper.sh mirror=http://127.0.0.1:$port/tamper
    run sh "$work/p-tamper" || fail "the install of the marked asset"
    reset
    [ -e "$work/ran" ] || fail "the marked asset did not run: the mark proves nothing"
    ok "tamper: a binary with one changed byte and the same size fails by its SHA-256 before it runs"
}

# A bundle from python3: tarbundle OUT SPEC..., SPEC NAME=FILE (a file),
# NAME@TARGET (a symbolic link).
tarbundle() {
    python3 -I -c 'import io, sys, tarfile
with tarfile.open(sys.argv[1], "w:gz", format=tarfile.PAX_FORMAT) as t:
    for s in sys.argv[2:]:
        if "=" in s:
            n, f = s.split("=", 1)
            d = open(f, "rb").read()
            i = tarfile.TarInfo(n)
            i.size, i.mode = len(d), 0o755
            t.addfile(i, io.BytesIO(d))
        else:
            n, l = s.split("@", 1)
            i = tarfile.TarInfo(n)
            i.type, i.linkname = tarfile.SYMTYPE, l
            t.addfile(i)' "$@" || fail "tarbundle"
}

c_bundle() {
    r=$work/rel
    mkdir -p "$r" "$work/tarlog"
    sig_standin
    for f in $assets; do cp "$work/m/good/$f" "$r/"; done
    cp "$installer" "$r/podlab-install.sh"
    python3 -I "$here/pins.py" bundle "$r/podlab-$version.tar.gz" "podlab-$version" "$r/podlab-install.sh" \
        "$r/$asset" > /dev/null || fail "pins.py bundle"
    # As the release: SHA256SUMS holds a line of the bundle, next to it.
    # shellcheck disable=SC2086 # assets is a list of names.
    python3 -I "$here/pins.py" sums "$r" $assets podlab-install.sh "podlab-$version.tar.gz" > /dev/null || fail "pins.py sums"
    echo "stand-in $(sum "$r/SHA256SUMS")" > "$r/SHA256SUMS.sigstore.json"
    # A shim of tar logs each run.
    real=$(command -v tar)
    printf '#!/bin/sh\nprintf "%%s\\n" "$*" >> "%s"\nexec "%s" "$@"\n' "$work/tar.log" "$real" > "$work/tarlog/tar"
    chmod 0755 "$work/tarlog/tar"
    : > "$work/tar.log"
    xpath=$work/cosign:$work/tarlog mirror=http://127.0.0.1:1/none env='PODLAB_DOWNLOADER=none'
    run sh "$work/p-bundle" --offline "$r/podlab-$version.tar.gz" || fail "the offline install of a signed bundle"
    reset
    expect 'the signature of SHA256SUMS: ok .*the bundle agrees with it' "the signed bundle"
    [ "$(sum "$work/p-bundle/$bin")" = "$(sum "$r/$asset")" ] || fail "the signed bundle did not install"
    grep -q -e "^-xof - podlab-$version/$asset\$" "$work/tar.log" || fail "tar did not unpack the file of the plan alone, with -o"
    ok "bundle: a signed bundle: the signature, the bundle against SHA256SUMS, then tar -o of the plan alone"

    # One changed byte of the bundle: refused before tar runs.
    mkdir -p "$work/rel-changed"
    cp "$r"/* "$work/rel-changed/"
    python3 -I -c 'import sys
d = bytearray(open(sys.argv[1], "rb").read())
d[len(d) // 2] ^= 0x01
open(sys.argv[1], "wb").write(d)' "$work/rel-changed/podlab-$version.tar.gz"
    : > "$work/tar.log"
    xpath=$work/cosign:$work/tarlog env='PODLAB_DOWNLOADER=none'
    run sh "$work/p-bundle-changed" --offline "$work/rel-changed/podlab-$version.tar.gz" && fail "a changed bundle installs"
    reset
    expect 'the SHA-256 does not agree with the signed SHA256SUMS' "a changed bundle"
    [ ! -s "$work/tar.log" ] || fail "tar read a changed bundle before its check"
    [ ! -e "$work/p-bundle-changed/$bin" ] || fail "a changed bundle installed a file"
    # No signature next to the bundle, with cosign there.
    rm "$work/rel-changed/SHA256SUMS.sigstore.json"
    cp "$r/podlab-$version.tar.gz" "$work/rel-changed/"
    xpath=$work/cosign env='PODLAB_DOWNLOADER=none'
    run sh "$work/p-bundle-nosig" --offline "$work/rel-changed/podlab-$version.tar.gz" && fail "a bundle with no signature installs with cosign"
    reset
    expect 'SHA256SUMS.sigstore.json: no such file; no file was changed.*PODLAB_COSIGN=none' "a bundle with no signature"
    [ ! -e "$work/p-bundle-nosig/$bin" ] || fail "a bundle with no signature installed a file"
    ok "bundle: a changed bundle fails before tar runs; a bundle with no signature fails with cosign there, with the knob"

    # The unpack: only a plain file of the plan under a safe name.
    top=podlab-$version
    tarbundle "$work/b-link.tar.gz" "$top/$asset@$work/m/good/$asset"
    tarbundle "$work/b-dots.tar.gz" "$top/../$asset=$r/$asset"
    tarbundle "$work/b-twice.tar.gz" "$top/$asset=$r/$asset" "$top/$asset@/bin/sh"
    tarbundle "$work/b-extra.tar.gz" "$top/$asset=$r/$asset" "$top/../escaped=$r/$asset" "$top/link@/etc"
    for c in link dots twice; do
        case $c in
            link) want="$asset: not a plain file in the bundle" ;;
            *) want="$asset: not in the bundle .* once, under a safe name" ;;
        esac
        run sh "$work/p-b-$c" --offline "$work/b-$c.tar.gz" && fail "a bundle ($c) installs"
        expect "$want" "a bundle ($c)"
        [ ! -e "$work/p-b-$c/$bin" ] || fail "a bundle ($c) installed a file"
        [ "$(temps "$work/p-b-$c")" = 0 ] || fail "a bundle ($c) left a temporary file"
    done
    : > "$work/tar.log"
    xpath=$work/tarlog
    run sh "$work/p-b-extra" --offline "$work/b-extra.tar.gz" || fail "a bundle with members outside the plan"
    reset
    [ "$(grep -e "^-x" "$work/tar.log")" = "-xof - $top/$asset" ] || { cp "$work/tar.log" "$work/out"; fail "a member outside the plan was unpacked"; }
    [ "$(sum "$work/p-b-extra/$bin")" = "$(sum "$r/$asset")" ] || fail "a bundle with members outside the plan did not install"
    ok "bundle: a link, a name with .. and a name twice are refused; a member outside the plan is not unpacked"
}

# The check of a secret file, by the core itself.
secret() { # FILE: the reason of a refusal, or ok
    # shellcheck disable=SC2086 # osenv is a list of words.
    env -i $osenv PATH="$PATH" INST_NAME=podlab INST_ENV=PODLAB sh -c \
        ". '$here/core.sh'; . '$here/core-net.sh'; . '$here/core-files.sh'; if inst_secret_ok \"\$1\"; then echo ok; else echo \"\$inst_why\"; fi" sh "$1"
}
c_secret() {
    s=$work/secret
    mkdir -p "$s"
    : > "$s/key"
    chmod 0600 "$s/key"
    [ "$(secret "$s/key")" = ok ] || fail "a file of mode 600 is refused: $(secret "$s/key")"
    chmod 0400 "$s/key"
    [ "$(secret "$s/key")" = ok ] || fail "a file of mode 400 is refused"
    for mode in 640 604 620 602 610 601; do
        chmod "$mode" "$s/key"
        case $(secret "$s/key") in *"has the mode"*"run chmod 600"*) ;; *) fail "a secret file of mode $mode is not refused" ;; esac
    done
    chmod 0600 "$s/key"
    ln -s "$s/key" "$s/link"
    case $(secret "$s/link") in *"is a symbolic link"*) ;; *) fail "a symbolic link to a secret file is not refused" ;; esac
    case $(secret "$s") in *"is not a file"*) ;; *) fail "a directory is not refused" ;; esac
    case $(secret "$s/none") in *"is not a file"*) ;; *) fail "a missing file is not refused" ;; esac
    more=''
    if [ "$(id -u)" = 0 ]; then
        cp "$s/key" "$s/other"
        chown 12345 "$s/other"
        case $(secret "$s/other") in *"is owned by the user id 12345"*) ;; *) fail "a secret file of another user is not refused" ;; esac
        more="$more, a file of another user"
    fi
    if command -v setfacl > /dev/null 2>&1 && setfacl -m u:12345:r "$s/key" 2> /dev/null; then
        case $(secret "$s/key") in *"has an ACL"*) ;; *) fail "a secret file with an ACL is not refused" ;; esac
        more="$more, an ACL"
    fi
    ok "secret: modes 600 and 400 pass; a bit of 077, a link, a directory and no file are refused$more"
}
