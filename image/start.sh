# Process 1 of the image: runs PostgreSQL, Rauthy and the Dusk server, and stops them together.
# With an external database it runs no PostgreSQL.
# The Dusk server runs this with bash, once it has checked the settings.
# Arguments: the data folder, the listen port, the Dusk server program, the log level, the default
# language, the public web address, the minutes for which a sign in is recent, and the database:
# bundled or external.
set -euo pipefail
# Job control: a background job must not ignore SIGINT, which stops PostgreSQL even while it starts.
set -m
umask 077

data="$1"
pgdata="$1/postgres"
identity="$1/identity"
secrets="$identity/secrets.env"
# The API keys of the identity provider, one file each, and the copy it reads at its first start.
keys="$identity/keys"
bootstrap="$identity/bootstrap"
# Exists until the first start of the identity provider is set up. The server removes it.
first_start="$identity/first-start"
port="$2"
server="$3"
log_level="$4"
language="$5"
public_url="$6"
recent_sign_in="$7"
database="$8"
# The secret of Dusk's own client at the identity provider, kept for the life of the deployment.
client_secret="$identity/keys/dusk-client"
# The mail server is for the Dusk server alone: no other part gets it. Its password is in no
# argument of a program.
export -n DUSK_SMTP_HOST DUSK_SMTP_PORT DUSK_SMTP_USER DUSK_SMTP_PASSWORD DUSK_SMTP_FROM DUSK_SMTP_MODE
# The settings of the database are for the Dusk server alone too.
export -n DUSK_DATABASE DUSK_DATABASE_HOST DUSK_DATABASE_PORT DUSK_DATABASE_NAME DUSK_DATABASE_USER \
  DUSK_DATABASE_PASSWORD DUSK_DATABASE_PASSWORD_FILE DUSK_DATABASE_TLS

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
# Names the step of the setup that runs, so that a setup that fails says how to go on.
step=
at_exit() {
  code=$?
  if [ "$code" -ne 0 ] && [ -n "$step" ]; then
    echo "could not $step in the data folder $data: the lines above say why. Once the cause is gone, start Dusk again" >&2
  fi
  flush_lines
}
trap at_exit EXIT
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
if [ "$database" = bundled ] && [ ! -d "$pgdata" ]; then
  step="make the database"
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

step="set up the identity provider"
if [ ! -f "$secrets" ]; then
  # A key id of its own, so that a search of the log for it finds no other word.
  key_id="$(new_secret)"
  key_id="key${key_id:0:8}"
  key="$(rauthy generate-enc-key --with-key-id "$key_id" 2>&5 | grep -o "$key_id/[A-Za-z0-9+/=]*")"
  generated="$(rauthy generate-secrets 2>&5)"
  raft="$(sed -n "s/^secret_raft = '\(.*\)'$/\1/p" <<< "$generated")"
  api="$(sed -n "s/^secret_api = '\(.*\)'$/\1/p" <<< "$generated")"
  if [ -z "$raft" ] || [ -z "$api" ]; then
    echo "could not create the identity provider's secrets" >&2
    exit 1
  fi
  printf '%s\n' "ENC_KEYS=$key" "ENC_KEY_ACTIVE=$key_id" "HQL_SECRET_RAFT=$raft" "HQL_SECRET_API=$api" > "$secrets.new"
  mv "$secrets.new" "$secrets"
fi

# Creates an API key: its file, as `<name>$<value>`, and its entry for the identity provider in
# `entries`. Arguments: the name, the rights, and for a key that expires the time in seconds. The
# values are in no argument of a program and no log.
entries=()
add_key() {
  local value expires=
  value="$(new_secret)$(new_secret)"
  if [ -z "$value" ]; then
    echo "could not create the identity provider's keys" >&2
    exit 1
  fi
  printf '%s$%s\n' "$1" "$value" > "$keys/$1"
  if [ -n "${3-}" ]; then
    expires="\"exp\":$3,"
  fi
  entries+=("{\"name\":\"$1\",$expires\"secret\":{\"Plain\":\"$value\"},\"access\":[$2]}")
}

# Creates Dusk's own client at the identity provider: its secret, and its entry for the identity
# provider. It is confidential, asks for MFA and has the authorization code flow, and refresh
# tokens to renew its sessions with.
add_client() {
  local value
  # The identity provider takes exactly 64 characters.
  value="$(new_secret)$(new_secret)"
  value="${value:0:64}"
  if [ -z "$value" ]; then
    echo "could not create the secret of the client at the identity provider" >&2
    exit 1
  fi
  printf '%s\n' "$value" > "$client_secret"
  printf '[{"id":"dusk","name":"Dusk","secret":{"Plain":"%s"},"redirect_uris":["%s/api/sign-in/callback"],"enabled":true,"flows_enabled":["authorization_code","refresh_token"],"access_token_alg":"EdDSA","id_token_alg":"EdDSA","auth_code_lifetime":60,"access_token_lifetime":1800,"scopes":["openid","email"],"default_scopes":["openid"],"challenges":["S256"],"force_mfa":true}]\n' \
    "$value" "$public_url" > "$bootstrap/clients.json"
}

# The identity provider reads its keys once, when its database is empty. So a first start that did
# not finish begins again: nobody could use that deployment yet, and the install key may have
# expired since.
if [ -f "$first_start" ] || [ ! -d "$identity/data" ]; then
  : > "$first_start"
  rm -rf "$identity/data" "$keys" "$bootstrap"
  mkdir "$keys" "$bootstrap"
  # The install key lives one day.
  add_key dusk-install '{"group":"Users","access_rights":["read","create","delete"]}' "$(($(date +%s) + 86400))"
  add_key dusk '{"group":"Users","access_rights":["read","create","update","delete"]},{"group":"Sessions","access_rights":["read","delete"]}'
  add_key dusk-password-policy '{"group":"Secrets","access_rights":["update"]}'
  add_key dusk-mfa '{"group":"Clients","access_rights":["read","update"]}'
  add_key dusk-recovery '{"group":"Users","access_rights":["read","delete"]},{"group":"Sessions","access_rights":["delete"]}'
  (IFS=,; printf '[%s]\n' "${entries[*]}") > "$bootstrap/api_keys.json"
  add_client
fi

# The identity provider creates admin@localhost, and writes a password it makes itself to the log.
# It gets this one, which is kept nowhere; the server removes the account.
admin_password="$(new_secret)"
if [ -z "$admin_password" ]; then
  echo "could not create a password for the identity provider" >&2
  exit 1
fi

step=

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
# A PostgreSQL that was killed leaves its lock file. Process numbers begin again in a container,
# so the number in it can by now be another program's, and PostgreSQL would not start. A
# PostgreSQL that runs works in its data folder: then the file stays, and no second one starts.
# Arguments: the lock file and the data folder it is for.
remove_left_lock() {
  [ -f "$1" ] && [ -O "$1" ] || return 0
  local owner
  owner="$(head -n 1 "$1")"
  # A minus sign stands before the number of a server for one user only.
  [ "/proc/${owner#-}/cwd" -ef "$2" ] || rm -f "$1"
}
postgres_pid=
parts=2
if [ "$database" = bundled ]; then
  remove_left_lock "$pgdata/postmaster.pid" "$pgdata"
  # The lock of the socket, which stays with the container. Its second line names the data folder.
  socket_lock=/var/run/postgresql/.s.PGSQL.5432.lock
  if [ -z "$loopback" ] && [ -f "$socket_lock" ]; then
    remove_left_lock "$socket_lock" "$(sed -n 2p "$socket_lock")"
  fi
  postgres -D "$pgdata" "${postgres_options[@]}" >&4 2>&1 &
  postgres_pid=$!
  parts=3
fi

(
  cd "$identity"
  set -a
  . "$secrets"
  # Its database makes temporary files, also where the system has no folder for them.
  SQLITE_TMPDIR="$identity"
  DISABLE_APP_VERSION_CHECK=true
  LOG_LEVEL=$rauthy_level
  LOG_LEVEL_DATABASE=$rauthy_level
  # Its access log shows whole paths, and some hold a token. The server logs each request.
  LOG_LEVEL_ACCESS=off
  NO_COLOR=1
  BOOTSTRAP_ADMIN_PASSWORD_PLAIN="$admin_password"
  # It gives up on a mail server that is not there, so the server's mail drop comes first.
  tries=0
  until (exec 9<> /dev/tcp/127.0.0.1/8025) 2>/dev/null || [ "$tries" -ge 100 ]; do
    sleep 0.1
    tries=$((tries + 1))
  done
  exec rauthy serve -c rauthy.toml
) >&5 2>&1 &
rauthy_pid=$!

# Its log lines are on standard output already; only a panic or the like comes through standard error.
DUSK_SMTP_HOST="${DUSK_SMTP_HOST-}" DUSK_SMTP_PORT="${DUSK_SMTP_PORT-}" \
  DUSK_SMTP_USER="${DUSK_SMTP_USER-}" DUSK_SMTP_PASSWORD="${DUSK_SMTP_PASSWORD-}" \
  DUSK_SMTP_FROM="${DUSK_SMTP_FROM-}" DUSK_SMTP_MODE="${DUSK_SMTP_MODE-}" \
  DUSK_DATABASE="${DUSK_DATABASE-}" DUSK_DATABASE_HOST="${DUSK_DATABASE_HOST-}" \
  DUSK_DATABASE_PORT="${DUSK_DATABASE_PORT-}" DUSK_DATABASE_NAME="${DUSK_DATABASE_NAME-}" \
  DUSK_DATABASE_USER="${DUSK_DATABASE_USER-}" DUSK_DATABASE_PASSWORD="${DUSK_DATABASE_PASSWORD-}" \
  DUSK_DATABASE_PASSWORD_FILE="${DUSK_DATABASE_PASSWORD_FILE-}" DUSK_DATABASE_TLS="${DUSK_DATABASE_TLS-}" \
  DUSK_DATA_DIR="$1" DUSK_LOG_LEVEL="$log_level" DUSK_DEFAULT_LANGUAGE="$language" DUSK_PUBLIC_URL="$public_url" DUSK_RECENT_SIGN_IN_MINUTES="$recent_sign_in" "$server" --listen "0.0.0.0:$port" --identity-provider 127.0.0.1:8081 --bundled-identity "$1/identity" &
dusk_pid=$!

# A signal sent just after a service started can be lost, so it is repeated until all have exited.
stop_all() {
  while [ -n "$(jobs -rp; jobs -sp)" ]; do
    kill -TERM "$dusk_pid" "$rauthy_pid" 2>/dev/null || true
    [ -z "$postgres_pid" ] || kill -INT "$postgres_pid" 2>/dev/null || true # PostgreSQL's fast shutdown
    # A paused process acts on those only once it runs again. PostgreSQL's own processes are
    # resumed too: the shutdown waits for each of them.
    kill -CONT "$dusk_pid" "$rauthy_pid" $postgres_pid \
      $([ -z "$postgres_pid" ] || cat "/proc/$postgres_pid/task/$postgres_pid/children" 2>/dev/null) \
      2>/dev/null || true
    sleep 0.2
  done
}
trap 'stop_all; exit 0' TERM INT

# Bash reports an ended job together with its source text. That stays out of the log.
exec 2>/dev/null

# One of the parts ending ends the container, so a restart policy can act.
# Not `wait -n`: it can miss a service that exited before the call.
# A paused service (kill -STOP) has not ended: it counts, and /ready says that it does not answer.
# Both lists come from one substitution, so they show one moment: with two, a pause or a resume in
# between would count a service twice or not at all.
while [ "$(echo $(jobs -rp; jobs -sp) | wc -w)" -eq "$parts" ]; do
  sleep 1
done
echo "a service stopped, stopping the others. The lines above say why: once the cause is gone, start Dusk again" >&3
stop_all
exit 1
