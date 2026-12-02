#!/bin/sh
# Ask the operator's fleet for a throwaway test machine, and reach it
# (docs/session-protocol.md, "A test machine"; T-1698).
#
#   sh scripts/test-machine.sh setup
#   sh scripts/test-machine.sh request [--size s|m|l] [--kind container|vm]
#       [--docker yes|no] [--ttl 2h] [--open OWNER/REPO] PURPOSE...
#   sh scripts/test-machine.sh wait OWNER/REPO#N [--timeout SECONDS]
#   sh scripts/test-machine.sh ssh NAME [COMMAND...]
#   sh scripts/test-machine.sh --self-test
#
# setup installs podssh (pinned by SHA-256) as the WebSocket lane of
# eph-ssh, the OpenSSH client with apt-get when ssh is missing, a key, the
# host key of the gateway, and a block "Host *.<domain>" in ~/.ssh/config.
# Each step is skipped when it is done. Then `ssh root@NAME.<domain>` works
# from a host whose only way out is HTTPS, through HTTPS_PROXY.
# request prints the title and the body of the issue, with the public key
# of setup; --open files the issue with `gh api` and prints its number.
# wait reads the comments of the issue until the first reply of the team:
# exit 0 on "Ready:", 1 on "Not accepted:" or "Destroyed:", 2 at the limit.
# EPH_SSH_URL names another gateway (default https://eph.ajam.dev).
set -eu

PODSSH_VERSION=${PODSSH_VERSION:-v1.1.0-beta.3}
ORIGIN=${EPH_SSH_URL:-https://eph.ajam.dev}
ORIGIN=${ORIGIN%/}
DOMAIN=${ORIGIN#*://}
DOMAIN=${DOMAIN%%/*}
tools=${PODCRATES_TOOLS:-$HOME/.local/podcrates}

say() { printf 'test-machine: %s\n' "$*" >&2; }
die() {
    say "$*"
    exit 1
}
usage() {
    awk 'NR > 1 && !/^#/ { exit } NR > 1' "$0" | sed 's/^# \{0,1\}//'
}

# The machine of a host name: its first label. A name is eph-, then 1 to
# 40 of a-z, 0-9 and -, as the gateway takes it.
machine_of() {
    m=${1%%.*}
    case $m in eph-*) ;; *) m=eph-$m ;; esac
    rest=${m#eph-}
    case $rest in '' | *[!a-z0-9-]*) return 1 ;; esac
    [ "${#rest}" -le 40 ] || return 1
    printf '%s\n' "$m"
}

# The ssh_config block, first in the file so that no earlier "Host *"
# wins; "Match all" gives the lines after it back to each host. The
# markers are those of the gateway's own setup.sh: each replaces the other.
write_config() {
    key=$1
    lane=$2
    conf=$HOME/.ssh/config
    touch "$conf"
    tmp=$conf.test-machine.$$
    {
        printf '# BEGIN eph-ssh (podcrates scripts/test-machine.sh)\n'
        printf 'Host *.%s\n' "$DOMAIN"
        printf '  ProxyCommand "%s" %%h\n' "$lane"
        printf '  User root\n'
        printf '  IdentityFile "%s"\n' "$key"
        printf '  IdentitiesOnly yes\n'
        printf '  StrictHostKeyChecking yes\n'
        printf '  ServerAliveInterval 30\n'
        printf '  ConnectTimeout 30\n'
        printf 'Match all\n'
        printf '# END eph-ssh\n'
        awk '/^# BEGIN eph-ssh/{skip=1} !skip{print} /^# END eph-ssh/{skip=0}' "$conf"
    } > "$tmp"
    chmod 600 "$tmp"
    mv "$tmp" "$conf"
}

# The ProxyCommand: podssh carries the bytes of ssh in a WebSocket to the
# gateway, through HTTPS_PROXY when it is set.
write_lane() {
    lane=$1
    podssh=$2
    tmp=$lane.$$
    {
        printf '#!/bin/sh\n'
        printf '# The ProxyCommand of ssh for *.%s (scripts/test-machine.sh of podcrates).\n' "$DOMAIN"
        # The text of the program: no expansion here.
        # shellcheck disable=SC2016
        printf 'm=${1%%%%.*}\n'
        # shellcheck disable=SC2016
        printf 'exec "%s" pipe - "wss://%s/ws/$m"\n' "$podssh" "$DOMAIN"
    } > "$tmp"
    chmod 755 "$tmp"
    mv "$tmp" "$lane"
}

# The answer of the gateway's known_hosts: one line or more, each
# "HOSTS TYPE KEY", HOSTS a list with commas of *.DOMAIN and DOMAIN alone
# (the gateway gives "*.DOMAIN,DOMAIN ssh-ed25519 ..."), and *.DOMAIN in
# the list of each line.
known_ok() {
    [ -n "$1" ] || return 1
    printf '%s\n' "$1" | awk -v d="$DOMAIN" '
        NF < 3 || $2 !~ /^(ssh-|ecdsa-)/ { bad = 1; next }
        {
            n = split($1, h, ",")
            wild = 0
            for (i = 1; i <= n; i++) {
                if (h[i] == "*." d) wild = 1
                else if (h[i] != d) bad = 1
            }
            if (!wild) bad = 1
        }
        END { exit bad }'
}

# The first key of ~/.ssh, as ssh tries them.
key_file() {
    for k in id_ed25519 id_ecdsa id_rsa; do
        if [ -f "$HOME/.ssh/$k" ]; then
            printf '%s\n' "$HOME/.ssh/$k"
            return 0
        fi
    done
    return 1
}

install_podssh() {
    case "$(uname -s)-$(uname -m)" in
        Linux-x86_64)
            name="podssh-x86_64-unknown-linux-musl"
            sum=3026e100ebcb5dc955e7fda7726506869fac0561b8e2ac26ef062f964effab33
            ;;
        Linux-aarch64 | Linux-arm64)
            name="podssh-aarch64-unknown-linux-musl"
            sum=9ece98a53cc233fba7d46a12ec0e0518b19dca75d0e1340d1908843d9f055fdc
            ;;
        Darwin-arm64)
            name="podssh-aarch64-apple-darwin"
            sum=4f1f62c710cf0da34bcba27c74a5c4b03f6ab9d57012cc0c9bd3e1d2c28820ee
            ;;
        Darwin-x86_64)
            name="podssh-x86_64-apple-darwin"
            sum=fb3d51eb1ce1577bad6bdc1979ebd9821d1cddec0dadd2fee6605952ce44439c
            ;;
        *) die "no pinned podssh for $(uname -s) $(uname -m)" ;;
    esac
    [ "$PODSSH_VERSION" = v1.1.0-beta.3 ] || die "the pins are for podssh v1.1.0-beta.3, not $PODSSH_VERSION"
    dir=$tools/podssh-$PODSSH_VERSION
    bin=$dir/$name
    mkdir -p "$dir"
    # A second setup checks the file again and downloads nothing.
    if ! sum_ok "$sum" "$bin"; then
        url=https://github.com/PodUtils/podssh/releases/download/$PODSSH_VERSION/$name
        i=0
        until curl -qfsSL --max-time 300 -o "$bin.part" "$url"; do
            i=$((i + 1))
            [ "$i" -lt 4 ] || die "could not download $url"
            sleep $((i * 5))
        done
        sum_ok "$sum" "$bin.part" || {
            rm -f "$bin.part"
            die "$name has another SHA-256 than $sum"
        }
        chmod 755 "$bin.part"
        mv "$bin.part" "$bin"
    fi
    printf '%s\n' "$bin"
}

sum_ok() {
    [ -f "$2" ] || return 1
    if command -v sha256sum > /dev/null 2>&1; then
        echo "$1  $2" | sha256sum -c - > /dev/null 2>&1
    else
        echo "$1  $2" | shasum -a 256 -c - > /dev/null 2>&1
    fi
}

install_ssh() {
    command -v ssh > /dev/null 2>&1 && command -v ssh-keygen > /dev/null 2>&1 && return 0
    sudo=none
    if [ "$(id -u)" = 0 ]; then
        sudo=
    elif command -v sudo > /dev/null 2>&1 && sudo -n -E true 2> /dev/null; then
        sudo="sudo -n -E"
    fi
    if command -v apt-get > /dev/null 2>&1 && [ "$sudo" != none ]; then
        DEBIAN_FRONTEND=noninteractive
        export DEBIAN_FRONTEND
        # $sudo is a list of words: not quoted on purpose.
        # shellcheck disable=SC2086
        $sudo apt-get install -y -qq --no-install-recommends openssh-client < /dev/null > /dev/null 2>&1 || {
            # shellcheck disable=SC2086
            $sudo apt-get update -qq < /dev/null > /dev/null 2>&1 || true
            # shellcheck disable=SC2086
            $sudo apt-get install -y -qq --no-install-recommends openssh-client < /dev/null > /dev/null
        }
    elif command -v apk > /dev/null 2>&1 && [ "$sudo" != none ]; then
        # shellcheck disable=SC2086
        $sudo apk add -q openssh-client openssh-keygen
    fi
    if ! command -v ssh > /dev/null 2>&1 || ! command -v ssh-keygen > /dev/null 2>&1; then
        die "install the OpenSSH client (ssh and ssh-keygen) by hand: no apt-get or apk, or no root and no sudo with no password"
    fi
}

setup() {
    umask 077
    mkdir -p "$HOME/.ssh" "$HOME/.local/bin" "$tools"
    podssh=$(install_podssh)
    say "podssh $PODSSH_VERSION: $podssh"
    install_ssh
    known=$(curl -qfsS --max-time 30 "$ORIGIN/known_hosts") || die "could not read $ORIGIN/known_hosts"
    known_ok "$known" || die "unexpected answer from $ORIGIN/known_hosts: each line must be 'HOSTS TYPE KEY', the hosts *.$DOMAIN or $DOMAIN"
    touch "$HOME/.ssh/known_hosts"
    grep -qxF "$known" "$HOME/.ssh/known_hosts" || printf '%s\n' "$known" >> "$HOME/.ssh/known_hosts"
    if ! key=$(key_file); then
        key=$HOME/.ssh/id_ed25519
        ssh-keygen -q -t ed25519 -N '' -C "test-machine@$(hostname 2> /dev/null || echo session)" -f "$key"
        say "made $key"
    fi
    lane=$HOME/.local/bin/eph-lane
    write_lane "$lane" "$podssh"
    write_config "$key" "$lane"
    say "ready: ssh root@NAME.$DOMAIN"
    say "key: $(ssh-keygen -lf "$key.pub")"
}

request_body() {
    size=$1 kind=$2 docker=$3 ttl=$4 purpose=$5 pubkey=$6
    printf '[test machine] requested\n'
    printf 'size: %s\nkind: %s\ndocker: %s\nttl: %s\npurpose: %s\n' "$size" "$kind" "$docker" "$ttl" "$purpose"
    [ -z "$pubkey" ] || printf 'pubkey: %s\n' "$pubkey"
}

request() {
    size=s kind=container docker=no ttl=2h repo=
    while [ "$#" -gt 0 ]; do
        case $1 in
            --size) size=${2:?}; shift 2 ;;
            --kind) kind=${2:?}; shift 2 ;;
            --docker) docker=${2:?}; shift 2 ;;
            --ttl) ttl=${2:?}; shift 2 ;;
            --open) repo=${2:?}; shift 2 ;;
            --) shift; break ;;
            -*) die "request: unknown flag $1" ;;
            *) break ;;
        esac
    done
    purpose=$*
    [ -n "$purpose" ] || die "request: give the purpose: one line, what you will build or test"
    case $size in s | m | l) ;; *) die "request: --size is s, m or l" ;; esac
    case $kind in container | vm) ;; *) die "request: --kind is container or vm" ;; esac
    case $docker in yes | no) ;; *) die "request: --docker is yes or no" ;; esac
    pubkey=
    if key=$(key_file) && [ -f "$key.pub" ]; then
        pubkey=$(cat "$key.pub")
    else
        say "no key: run setup first, or the first login waits for the operator"
    fi
    title="[test machine] requested: $purpose"
    body=$(request_body "$size" "$kind" "$docker" "$ttl" "$purpose" "$pubkey")
    if [ -z "$repo" ]; then
        printf '%s\n\n%s\n' "$title" "$body"
        return 0
    fi
    command -v gh > /dev/null 2>&1 || die "request --open needs gh; file the title and the body above with the tools of the harness"
    gh api "repos/$repo/issues" -f title="$title" -f body="$body" --jq '"\(.number) \(.html_url)"'
}

# The first line of the first comment of the team that answers the
# request, from the read-only mirror first, else from gh api.
first_reply() {
    repo=$1 n=$2
    json=$(curl -qfsS --max-time 30 "https://forge.web.pkgforge.dev/github/repos/$repo/issues/$n/comments?per_page=100&n=$$$(date +%s)" 2> /dev/null) ||
        json=$(gh api "repos/$repo/issues/$n/comments?per_page=100" 2> /dev/null) || return 0
    printf '%s' "$json" | python3 -I -c '
import json, sys
team = {"OWNER", "MEMBER", "COLLABORATOR"}
for c in json.load(sys.stdin):
    line = (c.get("body") or "").strip().splitlines()[:1]
    if c.get("author_association") in team and line and line[0].startswith(("Ready:", "Not accepted:", "Destroyed:")):
        print(line[0])
'
}

wait_reply() {
    ref=${1:?wait: give OWNER/REPO#N}
    shift
    limit=900
    [ "${1:-}" != --timeout ] || limit=${2:?}
    repo=${ref%#*}
    n=${ref##*#}
    case $n in '' | *[!0-9]*) die "wait: give OWNER/REPO#N, not $ref" ;; esac
    end=$(($(date +%s) + limit))
    while :; do
        line=$(first_reply "$repo" "$n" | tail -n 1)
        case $line in
            Ready:*)
                printf '%s\n' "$line"
                name=$(printf '%s\n' "$line" | grep -o 'eph-[a-z0-9-]*' | head -n 1)
                [ -z "$name" ] || say "connect: ssh root@$name.$DOMAIN"
                return 0
                ;;
            "Not accepted:"* | Destroyed:*)
                printf '%s\n' "$line"
                return 1
                ;;
        esac
        [ "$(date +%s)" -lt "$end" ] || {
            say "no reply of the team on $ref in $limit s"
            return 2
        }
        sleep 20
    done
}

ssh_to() {
    m=$(machine_of "${1:?ssh: give the machine NAME}") || die "ssh: not a name of a machine: $1"
    shift
    exec ssh "root@$m.$DOMAIN" "$@"
}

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
    body=$(request_body m vm no 2h "run the tests" "ssh-ed25519 AAAA k")
    check "the body starts with the title line" "$(printf '%s\n' "$body" | head -n 1)" "[test machine] requested"
    check "the body has the six fields" "$(printf '%s\n' "$body" | grep -c '^[a-z]*: ')" 6
    check "the body names the key" "$(printf '%s\n' "$body" | tail -n 1)" "pubkey: ssh-ed25519 AAAA k"
    check "no key gives no pubkey line" "$(request_body s container no 1h x "" | grep -c pubkey || true)" 0
    [ "$fail" = 0 ] && echo "test-machine self-test: passed"
    return "$fail"
}

case ${1:-} in
    setup) setup ;;
    request) shift && request "$@" ;;
    wait) shift && wait_reply "$@" ;;
    ssh) shift && ssh_to "$@" ;;
    --self-test) self_test ;;
    -h | --help) usage ;;
    *) usage >&2 && exit 64 ;;
esac
