#!/bin/sh
# Ask the operator's fleet for a throwaway test machine, and reach it
# (docs/session-protocol.md, "A test machine"; T-1698).
#
#   sh scripts/test-machine.sh setup
#   sh scripts/test-machine.sh request [--size s|m|l|xl] [--kind container|vm]
#       [--docker yes|no] [--ttl 2h] [--kvm required|not-required]
#       [--setup vanilla|basic|full] [--user root|user] [--disk 40G]
#       [--repo OWNER/REPO@REF] [--key FILE.pub]... [--field NAME=VALUE]...
#       [--open OWNER/REPO] PURPOSE...
#   sh scripts/test-machine.sh wait OWNER/REPO#N [--timeout SECONDS]
#   sh scripts/test-machine.sh send OWNER/REPO#N COMMAND [ARGUMENT...]
#   sh scripts/test-machine.sh ssh [--user] NAME [COMMAND...]
#   sh scripts/test-machine.sh --self-test   (scripts/test-machine-test.sh)
#
# setup installs podssh (pinned by SHA-256) as the WebSocket lane of
# eph-ssh, the OpenSSH client with apt-get when ssh is missing, a key, the
# host key of the gateway (checked against its pinned fingerprint), and a
# block "Host *.<domain>" in ~/.ssh/config. Each step is skipped when it is
# done. Then `ssh root@NAME.<domain>` works from a host whose only way out
# is HTTPS, through HTTPS_PROXY.
# request prints the title and the body of the issue in the form of spec 2
# (#279 of podcrates), with the public key of setup and each --key;
# --field adds a field that this script does not know; --open files the
# issue with `gh api` and prints its number.
# wait reads the comments of the issue until the reply of the team: it
# prints the first line and the block; exit 0 on "Ready:" or "Restarted:",
# 1 on "Not accepted:" or "Destroyed:", 2 at the limit. A "Queued:" line
# goes to stderr and the wait goes on.
# send posts a command of the fleet (release, extend 2h, status, key LINE,
# reboot, restart, reset, retry) and waits for its "Done:" or "Refused:".
# ssh --user logs in as the user of `user: user` (uid 1000).
# EPH_SSH_URL names another gateway (default https://eph.ajam.dev);
# EPH_GATEWAY_KEY another fingerprint of its host key.
set -eu

PODSSH_VERSION=${PODSSH_VERSION:-v1.1.0-beta.3}
ORIGIN=${EPH_SSH_URL:-https://eph.ajam.dev}
ORIGIN=${ORIGIN%/}
DOMAIN=${ORIGIN#*://}
DOMAIN=${DOMAIN%%/*}
tools=${PODCRATES_TOOLS:-$HOME/.local/podcrates}
# The fingerprint of the host key of the gateway (#279: a new key comes as
# a second line of known_hosts 7 days before the old one goes).
GATEWAY_KEY=${EPH_GATEWAY_KEY:-SHA256:YkTj5waCvest8fUX2b+WWBwEc8NlQz3hoDbMNfpmIgQ}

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
    fps=$(printf '%s\n' "$known" | ssh-keygen -lf - 2> /dev/null | awk '{print $2}')
    printf '%s\n' "$fps" | grep -qxF "$GATEWAY_KEY" ||
        die "no key of $ORIGIN/known_hosts has the fingerprint $GATEWAY_KEY (got: $(printf "%s " "$fps")); read #279 of podcrates, then set EPH_GATEWAY_KEY"
    touch "$HOME/.ssh/known_hosts"
    printf '%s\n' "$known" | while IFS= read -r line; do
        grep -qxF "$line" "$HOME/.ssh/known_hosts" || printf '%s\n' "$line" >> "$HOME/.ssh/known_hosts"
    done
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

# The body of spec 2: the title line, then one "name: value" line for each
# field, in the order given. Each argument is one "name: value".
request_body() {
    printf '[test machine] requested\nspec: 2\n'
    for field in "$@"; do
        printf '%s\n' "$field"
    done
}

request() {
    fields='' repo='' keys=''
    nl='
'
    add() { fields="$fields$1$nl"; }
    while [ "$#" -gt 0 ]; do
        case $1 in
            --size)
                case ${2:?} in s | m | l | xl) ;; *) die "request: --size is s, m, l or xl" ;; esac
                add "size: $2"
                ;;
            --kind)
                case ${2:?} in container | vm) ;; *) die "request: --kind is container or vm" ;; esac
                add "kind: $2"
                ;;
            --docker)
                case ${2:?} in yes | no) ;; *) die "request: --docker is yes or no" ;; esac
                add "docker: $2"
                ;;
            --kvm)
                case ${2:?} in required | not-required) ;; *) die "request: --kvm is required or not-required" ;; esac
                add "kvm: $2"
                ;;
            --setup)
                case ${2:?} in vanilla | basic | full) ;; *) die "request: --setup is vanilla, basic or full" ;; esac
                add "setup: $2"
                ;;
            --user)
                case ${2:?} in root | user) ;; *) die "request: --user is root or user" ;; esac
                add "user: $2"
                ;;
            --ttl) add "ttl: ${2:?}" ;;
            --disk) add "disk: ${2:?}" ;;
            --repo) add "repo: ${2:?}" ;;
            --key)
                [ -f "${2:?}" ] || die "request: no file $2"
                keys="$keys$(head -n 1 "$2")$nl"
                ;;
            --field)
                case ${2:?} in [a-z]*=*) ;; *) die "request: --field is NAME=VALUE" ;; esac
                add "${2%%=*}: ${2#*=}"
                ;;
            --open) repo=${2:?} ;;
            --) shift; break ;;
            -*) die "request: unknown flag $1" ;;
            *) break ;;
        esac
        shift 2
    done
    purpose=$*
    [ -n "$purpose" ] || die "request: give the purpose: one line, what you will build or test"
    case $purpose in *"$nl"*) die "request: the purpose is one line" ;; esac
    add "purpose: $purpose"
    if key=$(key_file) && [ -f "$key.pub" ]; then
        keys="$(cat "$key.pub")$nl$keys"
    elif [ -z "$keys" ]; then
        say "no key: run setup first, or the first login waits for the operator"
    fi
    while IFS= read -r k; do
        [ -z "$k" ] || add "pubkey: $k"
    done << EOF
$keys
EOF
    title="[test machine] requested: $purpose"
    body=$(
        set --
        while IFS= read -r f; do
            [ -z "$f" ] || set -- "$@" "$f"
        done << EOF
$fields
EOF
        request_body "$@"
    )
    if [ -z "$repo" ]; then
        printf '%s\n\n%s\n' "$title" "$body"
        return 0
    fi
    command -v gh > /dev/null 2>&1 || die "request --open needs gh; file the title and the body above with the tools of the harness"
    gh api "repos/$repo/issues" -f title="$title" -f body="$body" --jq '"\(.number) \(.html_url)"'
}

comments() {
    repo=$1 n=$2
    curl -qfsS --max-time 30 "https://forge.web.pkgforge.dev/github/repos/$repo/issues/$n/comments?per_page=100&n=$$$(date +%s)" 2> /dev/null ||
        gh api "repos/$repo/issues/$n/comments?per_page=100" 2> /dev/null
}

# The replies of the team that start with one of the words of $2 (separated
# by |), after the comment id $3: for each, "ID<TAB>FIRST LINE", and with
# $4 = block the lines of its first fenced block, each after a tab.
replies() {
    python3 -I -c '
import json, sys
team = {"OWNER", "MEMBER", "COLLABORATOR"}
words = tuple(sys.argv[1].split("|"))
after = int(sys.argv[2])
for c in json.load(sys.stdin):
    body = (c.get("body") or "").strip()
    lines = body.splitlines()
    if c.get("author_association") not in team or not lines or c["id"] <= after:
        continue
    if not lines[0].startswith(words):
        continue
    print("%d\t%s" % (c["id"], lines[0]))
    if sys.argv[3] == "block" and "```" in body:
        block = body.split("```")[1].split("\n", 1)[-1]
        for line in block.strip().splitlines():
            print("\t" + line)
' "$1" "$2" "$3"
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
    queued=
    while :; do
        out=$(comments "$repo" "$n" | replies "Ready:|Restarted:|Not accepted:|Destroyed:|Queued:" 0 block) || out=
        last=$(printf '%s\n' "$out" | grep -v '^	' | tail -n 1 | cut -f 2-)
        case $last in
            Ready:* | Restarted:*)
                id=$(printf '%s\n' "$out" | grep -v '^	' | tail -n 1 | cut -f 1)
                printf '%s\n' "$last"
                printf '%s\n' "$out" | awk -v id="$id" -F '\t' '$1 != "" { on = ($1 == id) } $1 == "" && on { print $2 }'
                ignored=$(printf '%s\n' "$out" | awk -v id="$id" -F '\t' '$1 != "" { on = ($1 == id) } $1 == "" && on && $2 ~ /^ignored: / { sub(/^ignored: /, "", $2); print $2 }')
                [ -z "$ignored" ] || [ "$ignored" = - ] || say "the fleet ignored: $ignored"
                name=$(printf '%s\n' "$last" | grep -o 'eph-[a-z0-9-]*' | head -n 1)
                [ -z "$name" ] || say "connect: sh $0 ssh $name"
                return 0
                ;;
            "Not accepted:"* | Destroyed:*)
                printf '%s\n' "$last"
                return 1
                ;;
            Queued:*)
                [ "$last" = "$queued" ] || say "$last"
                queued=$last
                ;;
        esac
        [ "$(date +%s)" -lt "$end" ] || {
            say "no reply of the team on $ref in $limit s"
            return 2
        }
        sleep 20
    done
}

# Post a command of the fleet as the first line of a comment, then wait
# for its answer: exit 0 on "Done:", 1 on "Refused:", 2 at the limit.
send() {
    ref=${1:?send: give OWNER/REPO#N}
    word=${2:?send: give the command: release, extend, status, key, reboot, restart, reset or retry}
    shift 2
    case $word in
        release | status | reboot | restart | reset | retry) [ "$#" = 0 ] || die "send: $word takes no argument" ;;
        extend) [ "$#" = 1 ] || die "send: extend takes one duration, as 2h" ;;
        key) [ "$#" -ge 2 ] || die "send: key takes one OpenSSH public key line" ;;
        *) die "send: unknown command $word" ;;
    esac
    repo=${ref%#*}
    n=${ref##*#}
    case $n in '' | *[!0-9]*) die "send: give OWNER/REPO#N, not $ref" ;; esac
    command -v gh > /dev/null 2>&1 || die "send needs gh"
    line=/$word
    [ "$#" = 0 ] || line="$line $*"
    id=$(gh api "repos/$repo/issues/$n/comments" -f body="$line" --jq .id) || die "send: could not post $line"
    end=$(($(date +%s) + 600))
    while :; do
        out=$(comments "$repo" "$n" | replies "Done:|Refused:" "$id" block) || out=
        first=$(printf '%s\n' "$out" | grep -v '^	' | head -n 1 | cut -f 2-)
        case $first in
            Done:*)
                printf '%s\n' "$out" | cut -f 2-
                return 0
                ;;
            Refused:*)
                printf '%s\n' "$first"
                return 1
                ;;
        esac
        [ "$(date +%s)" -lt "$end" ] || {
            say "no answer to $line on $ref in 600 s"
            return 2
        }
        sleep 20
    done
}

ssh_to() {
    login=root
    if [ "${1:-}" = --user ]; then
        login=user
        shift
    fi
    m=$(machine_of "${1:?ssh: give the machine NAME}") || die "ssh: not a name of a machine: $1"
    shift
    exec ssh "$login@$m.$DOMAIN" "$@"
}

# scripts/test-machine-test.sh reads the functions with TEST_MACHINE_LIB=1.
[ -z "${TEST_MACHINE_LIB:-}" ] || return 0
case ${1:-} in
    setup) setup ;;
    request) shift && request "$@" ;;
    wait) shift && wait_reply "$@" ;;
    send) shift && send "$@" ;;
    ssh) shift && ssh_to "$@" ;;
    --self-test) exec sh "$(dirname "$0")/test-machine-test.sh" ;;
    -h | --help) usage ;;
    *) usage >&2 && exit 64 ;;
esac
