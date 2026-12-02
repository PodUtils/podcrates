#!/bin/sh
# The self-test of scripts/test-machine.sh: its functions, with no network.
#
#   sh scripts/test-machine-test.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export TEST_MACHINE_LIB=1
# shellcheck source=test-machine.sh
. "$here/test-machine.sh"
self_test() {
    t=$(mktemp -d)
    trap 'rm -rf "$t"' EXIT
    fail=0
    check() {
        if [ "$2" = "$3" ]; then
            printf 'ok   %s\n' "$1"
        else
            printf 'FAIL %s: got [%s], want [%s]\n' "$1" "$2" "$3"
            fail=1
        fi
    }
    check "a host gives its first label" "$(machine_of eph-12021017-ab12.eph.ajam.dev)" eph-12021017-ab12
    check "a bare name takes eph-" "$(machine_of 12021017-ab12)" eph-12021017-ab12
    check "a name with a capital is refused" "$(machine_of eph-AB || echo refused)" refused
    check "an empty name is refused" "$(machine_of eph- || echo refused)" refused
    check "the known_hosts form of the gateway" "$(known_ok "*.eph.ajam.dev,eph.ajam.dev ssh-ed25519 AAAAC3Nz" && echo ok)" ok
    check "a wildcard alone" "$(known_ok "*.eph.ajam.dev ssh-ed25519 AAAAC3Nz" && echo ok)" ok
    check "another host in the list is refused" "$(known_ok "*.eph.ajam.dev,evil.example ssh-ed25519 AAAA" || echo refused)" refused
    check "a line with no wildcard is refused" "$(known_ok "eph.ajam.dev ssh-ed25519 AAAA" || echo refused)" refused
    check "an HTML page is refused" "$(known_ok "<html><body>oops</body></html>" || echo refused)" refused
    check "an empty answer is refused" "$(known_ok "" || echo refused)" refused
    HOME=$t
    mkdir -p "$t/.ssh"
    printf 'Host *\n  User me\n' > "$t/.ssh/config"
    write_config "$t/.ssh/id_ed25519" "$t/lane"
    write_config "$t/.ssh/id_ed25519" "$t/lane"
    check "a second setup keeps one block" "$(grep -c '^# BEGIN eph-ssh' "$t/.ssh/config")" 1
    check "the block is first" "$(head -n 1 "$t/.ssh/config")" "# BEGIN eph-ssh (podcrates scripts/test-machine.sh)"
    check "the lines of the user stay after the block" "$(tail -n 2 "$t/.ssh/config" | head -n 1)" "Host *"
    check "the ProxyCommand names the lane" "$(grep ProxyCommand "$t/.ssh/config")" "  ProxyCommand \"$t/lane\" %h"
    write_lane "$t/lane" /bin/echo
    check "the lane opens the WebSocket of the machine" "$("$t/lane" eph-ab12.eph.ajam.dev)" "pipe - wss://$DOMAIN/ws/eph-ab12"
    printf 'ssh-ed25519 AAAA k\n' > "$t/.ssh/id_ed25519.pub"
    : > "$t/.ssh/id_ed25519"
    printf 'ssh-ed25519 BBBB w\n' > "$t/w.pub"
    body=$(request --size xl --kind vm --kvm required --setup full --user user --repo PodUtils/podcrates@main --key "$t/w.pub" --field egress=none run the tests | sed 1,2d)
    check "the body starts with the title line" "$(printf '%s\n' "$body" | head -n 1)" "[test machine] requested"
    check "the body names spec 2" "$(printf '%s\n' "$body" | sed -n 2p)" "spec: 2"
    check "the body has each field" "$(printf '%s\n' "$body" | grep -c '^[a-z]*: ')" 11
    check "a field that the script does not know" "$(printf '%s\n' "$body" | grep '^egress')" "egress: none"
    check "the key of setup comes first" "$(printf '%s\n' "$body" | grep pubkey | head -n 1)" "pubkey: ssh-ed25519 AAAA k"
    check "each --key is a pubkey line" "$(printf '%s\n' "$body" | grep pubkey | tail -n 1)" "pubkey: ssh-ed25519 BBBB w"
    check "a size that does not exist is refused" "$( (request --size xxl x > /dev/null 2>&1) || echo refused)" refused
    check "the title holds the purpose" "$(request --size m run it | head -n 1)" "[test machine] requested: run it"
    # shellcheck disable=SC2016
    reply='[{"id": 5, "author_association": "MEMBER", "body": "Queued: position 1, a machine in about 4 minutes."},
 {"id": 6, "author_association": "NONE", "body": "Ready: fake"},
 {"id": 7, "author_association": "MEMBER", "body": "Ready: test machine `eph-1-ab` at `100.1.2.3` until T (m VM).\n\n```text\nspec: 2\nname: eph-1-ab\nignored: arch\n```\nmore"},
 {"id": 9, "author_association": "OWNER", "body": "Done: /extend 2h."}]'
    check "a reply of someone outside the team is not read" "$(printf '%s' "$reply" | replies "Ready:" 0 line | cut -f 1)" 7
    check "the block of a reply" "$(printf '%s' "$reply" | replies "Ready:" 0 block | sed -n 3p)" "	name: eph-1-ab"
    check "a Queued line is a reply" "$(printf '%s' "$reply" | replies "Queued:" 0 line | cut -f 1)" 5
    check "the answer after a command" "$(printf '%s' "$reply" | replies "Done:|Refused:" 8 line | cut -f 2)" "Done: /extend 2h."
    [ "$fail" = 0 ] && echo "test-machine self-test: passed"
    return "$fail"
}

self_test
