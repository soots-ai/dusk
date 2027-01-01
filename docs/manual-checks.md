# Manual checks

Checks that a person runs with a real device.

## Join with a passkey

The first administrator opens the invitation link, makes a passkey and is signed in.

### What you need

- A deployment that is reached over `https` at its `DUSK_PUBLIC_URL`, with a proxy in front of it.
  See [the image](image.md#run). The commands below are for the container `dusk` of that page.
- An empty deployment: nobody was invited on it before, or nobody finished.
- A device that can hold a passkey and checks that it is you: a computer or phone with a
  fingerprint, face or screen lock PIN, or a security key with a PIN.

### Steps

1. Wait until the deployment is ready. This prints `ready`:

   ```sh
   docker exec dusk dusk ready
   ```

2. Invite yourself, with your own email address in place of `first@example.org`:

   ```sh
   docker exec dusk dusk invite first@example.org
   ```

   It prints a link and waits. Leave it running.
3. Open the link on your device.
4. Pick **Passkey**, type a name for the passkey and press **Register**.
5. Confirm on the device. The page then says that it was successful (it speaks of a password, but
   you made none) and goes on after a few seconds.
6. At the sign in page, type the invited email address, press **Login** and confirm on the device
   again.

### What you must see

- The browser shows **Overview** of Dusk, signed in.
- The command of step 2 says that you made a passkey and ends with success: `echo $?` right after
  it prints `0`.
- The invitation is `joined`:

  ```sh
  docker exec dusk psql -c "SELECT email, status FROM invitation"
  ```

- You are a person who is `active`, with a `passkey_count` of `1`:

  ```sh
  docker exec dusk psql -c "SELECT email, status, passkey_count FROM person"
  ```

- Open the link of step 2 again, also in a private window: it is refused (`This link has expired
  already`).

## MFA with a real passkey

Every session of Dusk needs [MFA](sign-in.md#mfa). A person checks here that a sign in with a
passkey opens one.

### What you need

- A deployment as in [Join with a passkey](#join-with-a-passkey), and the same kind of device.
- An account with a passkey on that deployment. If you have none yet, do those steps first.

### Steps

1. **Do:** wait until the deployment is ready:

   ```sh
   docker exec dusk dusk ready
   ```

   **See:** it prints `ready`.

2. **Do:** open your `DUSK_PUBLIC_URL` in a private window and press **Continue to sign in**.

   **See:** the sign in page of the identity provider. Dusk shows nothing of the workspace.

3. **Do:** type your email address, press **Login** and confirm with the passkey on your device.

   **See:** your device asks for your fingerprint, face or PIN, and then the browser shows
   **Overview** of Dusk, signed in.

4. **Do:** look at how the newest session was opened (without a container,
   [sign in with psql](migrations.md#sign-in-with-psql)):

   ```sh
   docker exec dusk psql -c "SELECT auth_methods, end_reason FROM session ORDER BY issued_at DESC LIMIT 1"
   ```

   **See:** `auth_methods` is `{mfa}` and `end_reason` is empty.

5. **Do:** make the session due for renewal, reload the page in the browser and run the command of
   step 4 again:

   ```sh
   docker exec dusk psql -c "UPDATE session SET renew_at = now() WHERE ended_at IS NULL"
   ```

   **See:** you are still signed in and `end_reason` is still empty.

### The refusal

A person cannot check that a session without the passkey step is refused. Nobody can open the admin
console of the identity provider: its first start removes its only administrator,
`admin@localhost`, and no account that Dusk makes is an administrator there. The identity provider
also gives a session without MFA no code for Dusk.

The automated test `a_factor_enrolled_in_a_second_session_gives_the_first_no_mfa` in
`crates/dusk/tests/regress_mfa.rs` covers the refusal. It signs one person in with a password, which
only the test can set, enrols a passkey in a second session, and sees that the first session gets no
MFA and that Dusk refuses it. It needs Rauthy, PostgreSQL 17 and `chrome-headless-shell` on the
machine:

```sh
cargo test -p dusk --test regress_mfa
```
