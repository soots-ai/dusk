#!/bin/bash
# Process 1 of the image: runs PostgreSQL, Rauthy and the Dusk server, and stops them together.
set -euo pipefail
# Job control: a background job must not ignore SIGINT, which stops PostgreSQL even while it starts.
set -m
umask 077

pg_volume=/var/lib/postgresql/data
rauthy_volume=/var/lib/rauthy
pgdata="$pg_volume/pgdata"
secrets="$rauthy_volume/secrets.env"

trap 'exit 0' TERM INT

# Both first start steps write beside the target and rename, so an interrupted one starts over.
if [ ! -d "$pgdata" ]; then
  rm -rf "$pgdata.new"
  initdb -D "$pgdata.new" --username=postgres --encoding=UTF8 --auth-local=peer --auth-host=scram-sha-256 --no-instructions
  mv "$pgdata.new" "$pgdata"
fi

if [ ! -f "$secrets" ]; then
  key="$(rauthy generate-enc-key --with-key-id dusk | grep -o 'dusk/[A-Za-z0-9+/=]*')"
  generated="$(rauthy generate-secrets)"
  raft="$(sed -n "s/^secret_raft = '\(.*\)'$/\1/p" <<< "$generated")"
  api="$(sed -n "s/^secret_api = '\(.*\)'$/\1/p" <<< "$generated")"
  if [ -z "$raft" ] || [ -z "$api" ]; then
    echo "dusk-start: could not create the identity provider's secrets" >&2
    exit 1
  fi
  printf '%s\n' "ENC_KEYS=$key" ENC_KEY_ACTIVE=dusk "HQL_SECRET_RAFT=$raft" "HQL_SECRET_API=$api" > "$secrets.new"
  mv "$secrets.new" "$secrets"
fi

# No TCP listener: PostgreSQL is reached over its Unix socket only.
postgres -D "$pgdata" -c listen_addresses= &
postgres_pid=$!

(
  cd "$rauthy_volume"
  set -a
  . "$secrets"
  DISABLE_APP_VERSION_CHECK=true
  exec rauthy serve -c /etc/dusk/rauthy.toml
) &
rauthy_pid=$!

dusk --listen 0.0.0.0:8080 --identity-provider 127.0.0.1:8081 &
dusk_pid=$!

# A signal sent just after a service started can be lost, so it is repeated until all have exited.
stop_all() {
  while [ -n "$(jobs -rp)" ]; do
    kill -TERM "$dusk_pid" "$rauthy_pid" 2>/dev/null || true
    kill -INT "$postgres_pid" 2>/dev/null || true # PostgreSQL's fast shutdown
    sleep 0.2
  done
}
trap 'stop_all; exit 0' TERM INT

# One of the three ending ends the container, so a restart policy can act.
# Not `wait -n`: it can miss a service that exited before the call.
while [ "$(jobs -rp | wc -l)" -eq 3 ]; do
  sleep 1
done
echo "dusk-start: a service stopped, stopping the others" >&2
stop_all
exit 1
