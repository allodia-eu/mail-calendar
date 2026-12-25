#!/bin/sh
# Self-bootstrapping entrypoint for the deterministic Stalwart test harness.
#
# Stalwart has no configuration file: a fresh server boots into "bootstrap mode", is
# configured through its management API, and restarts to come up as a full server. This wrapper
# drives that sequence with `stalwart-cli apply` (Stalwart's own CLI, built into the image by
# ./Dockerfile), then seeds the shared dataset, so `docker compose up` yields an identical, ready
# server every time:
#
#   1. start the server (bootstrap mode if the store is empty),
#   2. complete setup (no ACME, no DKIM) and restart into a full server,
#   3. apply the harness configuration below and restart, since Stalwart reads it at startup,
#   4. seed mail (IMAP over TLS) and calendars (CalDAV over plain HTTP),
#   5. write a readiness marker and run the server in the foreground.
#
# HARNESS_SEED=0 applies alice alone and seeds nothing: the sign-in server (`stalwart-oauth` in
# docker-compose.yml) needs an account to sign in as and nothing to read.
#
# It is idempotent: every plan is an `upsert` or a singleton `update`, which converges on a warm
# data volume rather than duplicating, and the content seeder clears before it appends.
set -eu

CONFIG="${STALWART_CONFIG:-/etc/stalwart/config.json}"
HTTP="http://127.0.0.1:8080"
ADMIN_PW="${HARNESS_ADMIN_PW:-harness-admin-pw}"
MARKER="/var/lib/stalwart/.harness-ready"

log() { printf '[harness] %s\n' "$1"; }

# The CLI caches the server's schema under $HOME, and the image's user has no home directory.
cli() {
  HOME=/tmp stalwart-cli --no-color --url "$HTTP" --user admin --password "$ADMIN_PW" "$@"
}

# Applies the NDJSON plan on stdin, stopping the entrypoint (and so the container) on any failure.
apply() {
  if ! out=$(cli apply --quiet --stdin 2>&1); then
    log "FAILED to apply a configuration plan: $out"
    exit 1
  fi
  log "$out"
}

start_server() {
  stalwart --config "$CONFIG" &
  SRV=$!
}

stop_server() {
  kill "$SRV" 2>/dev/null || true
  wait "$SRV" 2>/dev/null || true
}

wait_http() {
  i=0
  until curl -sf "$HTTP/healthz/live" >/dev/null 2>&1; do
    i=$((i + 1))
    [ "$i" -gt 90 ] && {
      log "server HTTP never became ready"
      return 1
    }
    sleep 1
  done
}

restart_server() {
  log "restarting: $1"
  stop_server
  start_server
  wait_http
}

trap 'stop_server; exit 0' TERM INT

rm -f "$MARKER"
log "starting Stalwart"
start_server
wait_http

# Only a server in bootstrap mode has the Bootstrap object; a full server answers that it is not
# found. Any other answer (a refused login, a schema this CLI cannot read) stops here, because
# reading it as "already bootstrapped" skips setup and fails later on a missing account.
in_bootstrap_mode() {
  if out=$(cli get Bootstrap singleton 2>&1); then
    return 0
  fi
  case "$out" in
    *"Bootstrap singleton not found"*) return 1 ;;
  esac
  log "FAILED to read the Bootstrap object: $out"
  exit 1
}

if in_bootstrap_mode; then
  log "completing first-run bootstrap"
  # The mail domain is stated rather than derived: Stalwart derives it from the hostname, and the
  # sign-in server's hostname is `localhost`, which derives to `example.org`.
  apply <<'EOF'
{"@type":"update","object":"Bootstrap","value":{"defaultDomain":"test.local","requestTlsCertificate":false,"generateDkimKeys":false}}
EOF
  restart_server "into a full server"
else
  log "store already bootstrapped; skipping setup"
fi

# alice, on both servers. The anonymous rate limit goes because every request a test sends comes
# from one address: a few sign-in runs in a row pass the default and get `429`, which a sign-in
# pre-flight reads as "this server offers no sign-in". The ban on failed sign-ins goes for the same
# reason: suites refuse sign-ins on purpose (a changed password, a wrong one typed), the default bans
# the Docker gateway for good after 100 in a day, and a banned address is answered with a closed
# connection, which every client reads as the server being down. The per-account request limits
# (1,000 signed-in HTTP requests and 2,000 IMAP commands a minute) go because every live suite signs
# in as alice: one full run can pass them, and IMAP then answers `NO [LIMIT]`.
#
# Nothing leaves the box. Every recipient is routed to local delivery, so a message to any domain
# but test.local bounces inside the container with "Mailbox not found", and the server never looks
# up an MX or opens a connection to one. A reply to a seeded fixture is addressed to its sender
# (news@example.com, organiser@example.org, ahmed.elamrani@example.eu), and the default `mx` route
# would really try to deliver it, from the developer's own IP address.
apply <<'EOF'
{"@type":"upsert","object":"Domain","matchOn":["name"],"value":{"domain":{"name":"test.local"}}}
{"@type":"upsert","object":"Account","matchOn":["name"],"value":{"alice":{"@type":"User","name":"alice","domainId":"#domain","description":"Alice Tester","credentials":{"0":{"@type":"Password","secret":"harness-alice-pw"}},"roles":{"@type":"User"}}}}
{"@type":"update","object":"Http","value":{"rateLimitAnonymous":null,"rateLimitAuthenticated":null}}
{"@type":"update","object":"Imap","value":{"rateLimit":null}}
{"@type":"update","object":"Security","value":{"authBanRate":null}}
{"@type":"update","object":"MtaOutboundStrategy","value":{"route":{"else":"'local'","match":{}}}}
EOF

# The shared-mailbox fixture's first half: `support`, a group mailbox with no sign-in of its own,
# with alice as a member, so her session lists it beside her own (RFC 8620 §1.6.2) and her IMAP
# login reaches it under `Shared Folders` (RFC 2342). seed.sh holds the second half.
#
# bob and dave, and STARTTLS listeners for IMAP (143) and SMTP submission (587). Stalwart supports
# both but recommends implicit TLS (993/465), so a fresh bootstrap has neither; they are here to
# exercise the engine's STARTTLS transports, which real, older servers require.
if [ "${HARNESS_SEED:-1}" != 0 ]; then
  apply <<'EOF'
{"@type":"upsert","object":"Domain","matchOn":["name"],"value":{"domain":{"name":"test.local"}}}
{"@type":"upsert","object":"Account","matchOn":["name"],"value":{"bob":{"@type":"User","name":"bob","domainId":"#domain","description":"Bob Tester","credentials":{"0":{"@type":"Password","secret":"harness-bob-pw"}},"roles":{"@type":"User"}}}}
{"@type":"upsert","object":"Account","matchOn":["name"],"value":{"dave":{"@type":"User","name":"dave","domainId":"#domain","description":"Dave Tester","credentials":{"0":{"@type":"Password","secret":"harness-dave-pw"}},"roles":{"@type":"User"}}}}
{"@type":"upsert","object":"Account","matchOn":["name"],"value":{"support":{"@type":"Group","name":"support","domainId":"#domain","description":"Support Team"}}}
{"@type":"upsert","object":"Account","matchOn":["name"],"value":{"alice":{"@type":"User","name":"alice","domainId":"#domain","description":"Alice Tester","credentials":{"0":{"@type":"Password","secret":"harness-alice-pw"}},"roles":{"@type":"User"},"memberGroupIds":{"#support":true}}}}
{"@type":"upsert","object":"NetworkListener","matchOn":["name"],"value":{"imap":{"name":"imap","bind":{"[::]:143":true},"protocol":"imap","useTls":true,"implicitTls":false},"submission":{"name":"submission","bind":{"[::]:587":true},"protocol":"smtp","useTls":true,"implicitTls":false}}}
EOF
fi

restart_server "to bind new listeners and read the settings above"

if [ "${HARNESS_SEED:-1}" != 0 ]; then
  log "seeding shared dataset"
  SEED_DIR="${SEED_DIR:-/harness/seed}" /bin/sh /harness/seed.sh
fi

# The HTTPS front's certificate (`stalwart-oauth-front` in docker-compose.yml), minted here because
# this image carries openssl and nginx's does not. Self-signed and not a CA, because a debug build
# adds it as a trust anchor for exactly these two names; kept across restarts so a client that has
# already read it keeps verifying.
if [ -n "${HARNESS_FRONT_TLS_DIR:-}" ] && [ ! -s "$HARNESS_FRONT_TLS_DIR/front.pem" ]; then
  log "minting the HTTPS front's certificate"
  openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 3650 \
    -subj "/CN=Stalwart harness sign-in front" \
    -addext "subjectAltName=DNS:localhost,IP:127.0.0.1" \
    -addext "basicConstraints=critical,CA:FALSE" \
    -addext "extendedKeyUsage=serverAuth" \
    -keyout "$HARNESS_FRONT_TLS_DIR/front.key" -out "$HARNESS_FRONT_TLS_DIR/front.pem" 2>/dev/null
fi
# A second, for the front's DAV listener: the same names under a key of its own, which no debug
# build is handed, so a dial to it is refused the way a server with its own certificate is.
UNTRUSTED="${HARNESS_FRONT_TLS_DIR:-}/${HARNESS_UNTRUSTED_CERT:-}"
if [ -n "${HARNESS_FRONT_TLS_DIR:-}" ] && [ -n "${HARNESS_UNTRUSTED_CERT:-}" ] && [ ! -s "$UNTRUSTED.pem" ]; then
  log "minting the untrusted DAV listener's certificate"
  openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 3650 \
    -subj "/CN=Stalwart harness untrusted DAV" \
    -addext "subjectAltName=DNS:localhost,IP:127.0.0.1" \
    -addext "basicConstraints=critical,CA:FALSE" \
    -addext "extendedKeyUsage=serverAuth" \
    -keyout "$UNTRUSTED.key" -out "$UNTRUSTED.pem" 2>/dev/null
fi

touch "$MARKER"
log "harness ready"

wait "$SRV"
