# Process 1 of the image: runs PostgreSQL, Rauthy and the Dusk server, and stops them together.
# The Dusk server runs this with bash, once it has checked the settings.
# Arguments: the data folder, the listen port, the Dusk server program, the log level and the
# default language.
set -euo pipefail
# Job control: a background job must not ignore SIGINT, which stops PostgreSQL even while it starts.
set -m
umask 077

pgdata="$1/postgres"
identity="$1/identity"
secrets="$identity/secrets.env"
admin_password="$identity/admin-password"
port="$2"
server="$3"
log_level="$4"
language="$5"

# Every line of standard output starts with the name of the part that wrote it. The server names
# its own lines; all other output, errors included, goes through one of these:
# 3 for this script and the server's errors, 4 for PostgreSQL, 5 for the identity provider.
exec 3> >(exec sed -u 's/^/dusk: /')
dusk_lines_pid=$!
exec 4> >(exec sed -u 's/^/postgres: /')
postgres_lines_pid=$!
exec 5> >(exec sed -u 's/^/rauthy: /')
rauthy_lines_pid=$!
exec 2>&3

# Waits until the last lines are written: what is still in a pipe is lost when process 1 ends.
flush_lines() {
  exec 2>&1 3>&- 4>&- 5>&-
  tries=0
  while { kill -0 "$dusk_lines_pid" || kill -0 "$postgres_lines_pid" || kill -0 "$rauthy_lines_pid"; } 2>/dev/null && [ "$tries" -lt 20 ]; do
    sleep 0.1
    tries=$((tries + 1))
  done
}
trap flush_lines EXIT
trap 'exit 0' TERM INT

# A random value from the identity provider's own generator.
new_secret() {
  rauthy generate-secrets 2>&5 | sed -n "s/^secret_api = '\(.*\)'$/\1/p"
}

# PostgreSQL is reached over its Unix socket only, as in the image. A machine without a folder
# for that socket gets loopback TCP, where a sign in needs a password.
loopback=
if [ ! -w /var/run/postgresql ]; then
  loopback=yes
fi

# Both first start steps write beside the target and rename, so an interrupted one starts over.
if [ ! -d "$pgdata" ]; then
  rm -rf "$pgdata.new"
  pwfile=()
  if [ -n "$loopback" ]; then
    database_password="$(new_secret)"
    if [ -z "$database_password" ]; then
      echo "could not create the database's password" >&2
      exit 1
    fi
    # The server reads it from here. It is in no argument and no log.
    printf '%s\n' "$database_password" > "$1/postgres-password"
    pwfile=(--pwfile="$1/postgres-password")
  fi
  initdb -D "$pgdata.new" --username=postgres --encoding=UTF8 --auth-local=peer --auth-host=scram-sha-256 "${pwfile[@]}" --no-instructions >&4 2>&1
  mv "$pgdata.new" "$pgdata"
fi

if [ ! -f "$secrets" ]; then
  # A key id of its own, so that a search of the log for it finds no other word.
  key_id="$(new_secret)"
  key_id="key${key_id:0:8}"
  key="$(rauthy generate-enc-key --with-key-id "$key_id" 2>&5 | grep -o "$key_id/[A-Za-z0-9+/=]*")"
  generated="$(rauthy generate-secrets 2>&5)"
  raft="$(sed -n "s/^secret_raft = '\(.*\)'$/\1/p" <<< "$generated")"
  api="$(sed -n "s/^secret_api = '\(.*\)'$/\1/p" <<< "$generated")"
  # The password of admin@localhost. Given to the identity provider, it is never written to the log.
  password="$(new_secret)"
  if [ -z "$raft" ] || [ -z "$api" ] || [ -z "$password" ]; then
    echo "could not create the identity provider's secrets" >&2
    exit 1
  fi
  printf '%s\n' "$password" > "$admin_password"
  printf '%s\n' "ENC_KEYS=$key" "ENC_KEY_ACTIVE=$key_id" "HQL_SECRET_RAFT=$raft" "HQL_SECRET_API=$api" > "$secrets.new"
  mv "$secrets.new" "$secrets"
fi

postgres_level=warning
# Above info the identity provider logs what requests carry, tokens included.
rauthy_level=info
case "$log_level" in
  error)
    postgres_level=error
    rauthy_level=error
    ;;
  warn) rauthy_level=warn ;;
  debug | trace) postgres_level=debug1 ;;
esac

# The log stays on standard error, never in a file. No statement and no detail of an error is
# logged: both can hold a password.
postgres_options=(-c logging_collector=off -c log_destination=stderr
  -c "log_min_messages=$postgres_level" -c log_statement=none
  -c log_min_error_statement=panic -c log_error_verbosity=terse)
if [ -n "$loopback" ]; then
  postgres_options+=(-c listen_addresses=127.0.0.1 -c unix_socket_directories=)
else
  postgres_options+=(-c listen_addresses=)
fi
postgres -D "$pgdata" "${postgres_options[@]}" >&4 2>&1 &
postgres_pid=$!

(
  cd "$identity"
  set -a
  . "$secrets"
  DISABLE_APP_VERSION_CHECK=true
  LOG_LEVEL=$rauthy_level
  LOG_LEVEL_DATABASE=$rauthy_level
  # Its access log shows whole paths, and some hold a token. The server logs each request.
  LOG_LEVEL_ACCESS=off
  NO_COLOR=1
  if [ -f "$admin_password" ]; then
    BOOTSTRAP_ADMIN_PASSWORD_PLAIN="$(cat "$admin_password")"
  fi
  exec rauthy serve -c rauthy.toml
) >&5 2>&1 &
rauthy_pid=$!

# Its log lines are on standard output already; only a panic or the like comes through standard error.
DUSK_DATA_DIR="$1" DUSK_LOG_LEVEL="$log_level" DUSK_DEFAULT_LANGUAGE="$language" "$server" --listen "0.0.0.0:$port" --identity-provider 127.0.0.1:8081 &
dusk_pid=$!

# A signal sent just after a service started can be lost, so it is repeated until all have exited.
stop_all() {
  while [ -n "$(jobs -rp; jobs -sp)" ]; do
    kill -TERM "$dusk_pid" "$rauthy_pid" 2>/dev/null || true
    kill -INT "$postgres_pid" 2>/dev/null || true # PostgreSQL's fast shutdown
    # A paused process acts on those only once it runs again. PostgreSQL's own processes are
    # resumed too: the shutdown waits for each of them.
    kill -CONT "$dusk_pid" "$rauthy_pid" "$postgres_pid" \
      $(cat "/proc/$postgres_pid/task/$postgres_pid/children" 2>/dev/null) 2>/dev/null || true
    sleep 0.2
  done
}
trap 'stop_all; exit 0' TERM INT

# Bash reports an ended job together with its source text. That stays out of the log.
exec 2>/dev/null

# One of the three ending ends the container, so a restart policy can act.
# Not `wait -n`: it can miss a service that exited before the call.
# A paused service (kill -STOP) has not ended: it counts, and /ready says that it does not answer.
# Both lists come from one substitution, so they show one moment: with two, a pause or a resume in
# between would count a service twice or not at all.
while [ "$(echo $(jobs -rp; jobs -sp) | wc -w)" -eq 3 ]; do
  sleep 1
done
echo "a service stopped, stopping the others" >&3
stop_all
exit 1
