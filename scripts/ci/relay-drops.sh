#!/bin/sh
# The drops of reverse sockets through `podrelay serve` on this host (T-3370,
# podssh's `relay-serve-live.sh drops`): the daemon on the loopback with a
# certificate of a CA of this run and a forward secret of this run, then
# `reverse_drops_live` of pod-relay against it until PODSSH_DROPS_UNTIL (Unix
# seconds; else 15 minutes). On a runner no platform restarts the daemon, so
# a drop with no Close is the path's. The test reaches github.com:22 through
# the forward road. It prints no token and no secret.
#
# Usage: sh scripts/ci/relay-drops.sh PODRELAY
set -eu

PODRELAY=${1:?usage: relay-drops.sh PODRELAY}
NAME=relay-a.test
FK=$(mktemp -d)
DAEMON=
cleanup() {
    [ -n "$DAEMON" ] && kill "$DAEMON" 2>/dev/null
    rm -rf "$FK"
}
trap cleanup EXIT INT TERM

# A CA of this run and the leaf of $NAME, with a config of its own so that no
# default openssl.cnf of the host adds extensions.
printf '[req]\ndistinguished_name = dn\n[dn]\n' >"$FK/req.cnf"
printf 'subjectAltName=DNS:%s\nbasicConstraints=CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=serverAuth\n' \
    "$NAME" >"$FK/ext"
umask 077
openssl req -config "$FK/req.cnf" -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 2 \
    -subj /CN=podrelay-drops-ca -addext basicConstraints=critical,CA:TRUE \
    -addext keyUsage=critical,keyCertSign,cRLSign -keyout "$FK/ca.key" -out "$FK/ca.pem" >"$FK/openssl.log" 2>&1
openssl req -config "$FK/req.cnf" -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -subj "/CN=$NAME" \
    -keyout "$FK/relay.key" -out "$FK/relay.csr" >>"$FK/openssl.log" 2>&1
openssl x509 -req -in "$FK/relay.csr" -CA "$FK/ca.pem" -CAkey "$FK/ca.key" -CAcreateserial -days 2 \
    -extfile "$FK/ext" -out "$FK/relay.pem" >>"$FK/openssl.log" 2>&1
# The forward secret of this run: random, never printed.
openssl rand -hex 32 >"$FK/forward-secret"

"$PODRELAY" serve --name "$NAME" --cert "$FK/relay.pem" --key "$FK/relay.key" \
    --forward-secret "$FK/forward-secret" --https 127.0.0.1:0 --port-file "$FK/port" \
    --http off --stun off --qad off --no-cover 2>"$FK/daemon.log" &
DAEMON=$!
i=0
while [ ! -s "$FK/port" ]; do
    i=$((i + 1))
    [ "$i" -le 300 ] || { echo "relay-drops: podrelay did not start" >&2; cat "$FK/daemon.log" >&2; exit 1; }
    sleep 0.1
done
PORT=$(cat "$FK/port")
echo "relay-drops: podrelay serve at $NAME:$PORT"

export PODSSH_LIVE_RELAY="$NAME:$PORT" PODSSH_LIVE_RELAY_ADDR="$NAME=127.0.0.1" SSL_CERT_FILE="$FK/ca.pem"
rc=0
cargo test --locked -p pod-relay --all-features --test reverse_drops_live -- --ignored --nocapture || rc=$?
echo "relay-drops: the last lines of podrelay:"
tail -n 40 "$FK/daemon.log"
[ "$rc" = 0 ] || { echo "relay-drops: the run of the drops failed (exit $rc)" >&2; exit 1; }
echo "relay-drops: ok"
