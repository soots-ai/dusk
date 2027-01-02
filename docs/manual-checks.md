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

- Open the link of step 2 again, also in a private window: it is refused (`This link has already
  been used`).

## Add a backup passkey

A person with one passkey is asked to add a second one. A person checks here that this works with a
real security key or phone.

### What you need

- A deployment that is reached over `https` at its `DUSK_PUBLIC_URL`, as in
  [Join with a passkey](#join-with-a-passkey).
- A person on that deployment with one passkey. A person who just joined has one.
- The device with that passkey, and a second one for the backup: a security key with a PIN, or a
  phone with a screen lock that your browser can use for passkeys.

### Steps

1. **Do:** sign in to Dusk and open **Overview**.

   **See:** under **Needs attention** there is **Add a backup passkey**. **Settings**, **Account**
   says `1` beside **Passkeys**.

2. **Do:** on **Overview**, press **Add passkey**.

   **See:** the account page of the identity provider, with your email address. If it asks you to
   sign in first, do so with the passkey you have.

3. **Do:** open **MFA**, press **Register New Passkey**, press **Authenticate** if it asks for that,
   and confirm with the passkey you have.

   **See:** a field **Passkey Name**.

4. **Do:** type a name such as `backup` and press **Register**. In the window of your browser,
   choose the security key or the phone (a phone: scan the code it shows), and confirm there.

   **See:** the account page lists two passkeys under **MFA** (open **MFA** again if it shows another
   tab).

5. **Do:** go back to Dusk with the **Back** button of the browser, or open your `DUSK_PUBLIC_URL`
   again.

   **See:** **Add a backup passkey** is gone from **Overview**, and **Settings**, **Account** says
   `2` beside **Passkeys**.

6. **Do:** sign out in **Settings**, **Account**, then sign in again and use the new passkey.

   **See:** you are signed in.

## MFA with a real passkey

While MFA is required, as it is by default, every session of Dusk needs [MFA](sign-in.md#mfa). A
person checks here that a sign in with a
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

## Recover a locked out administrator

The administrator makes a new passkey with a link that [`dusk recover`](image.md#recover-an-administrator)
prints on the server host. The old passkey and the old sessions stop working.

### What you need

- A deployment as in [Join with a passkey](#join-with-a-passkey), and the same kind of device.
- The first administrator of that deployment, with a passkey. If you have none yet, do those steps
  first. The commands below use `first@example.org`: put that person's address in its place.

### Steps

1. **Do:** open your `DUSK_PUBLIC_URL`, sign in with your passkey and leave the window open.

   **See:** **Overview** of Dusk, signed in.

2. **Do:** look at who you are in the database:

   ```sh
   docker exec dusk psql -c "SELECT id, email, status FROM person"
   ```

   **See:** your address, `active`. Note the `id`.

3. **Do:** on the server host, run:

   ```sh
   docker exec dusk dusk recover first@example.org
   ```

   **See:** it says that the passkeys are removed and the sessions are ended, prints one link that
   lasts 30 minutes, and ends with success: `echo $?` right after it prints `0`.

4. **Do:** reload the window of step 1.

   **See:** you are signed out: the page says **Your session was ended**.

5. **Do:** in a new private window, open your `DUSK_PUBLIC_URL`, press **Continue to sign in**,
   type your address and press **Login**. Then open the window again, press **Passkey** and, if your
   device offers your old passkey, pick it.

   **See:** your old passkey does not sign you in, either way. After **Login** the page asks for a
   password, which you do not have, instead of your passkey. After **Passkey** the browser stays at
   the sign in page of the identity provider. Dusk shows nothing of the workspace.

6. **Do:** open the link of step 3 on your device. Pick **Passkey**, type a name for the passkey,
   press **Register** and confirm on the device. The device may keep the old passkey in its list:
   it no longer works.

   **See:** for a few seconds the page shows these words, so watch for them (they speak of a
   password, but you made none):

   > The password has been updated successfully.
   > You will be redirected in 5 seconds.

   Then it goes on by itself. In a browser set to another language the words are in that language.

7. **Do:** at the sign in page, type your address, press **Login** and confirm with the new
   passkey.

   **See:** **Overview** of Dusk, signed in.

8. **Do:** run the command of step 2 again.

   **See:** the same `id` as before. You are still an administrator:

   ```sh
   docker exec dusk psql -c "SELECT role FROM role_assignment WHERE ended_at IS NULL"
   ```

9. **Do:** look at the security events of the run:

   ```sh
   docker exec dusk psql -c "SELECT sequence, occurred_at, content FROM security_event JOIN security_event_payload USING (sequence) WHERE action = 'account.recovery' ORDER BY sequence"
   ```

   **See:** two new events, with the time of step 3: one with the outcome `started` and one with
   `done`, both with your `id` as `person`.

10. **Do:** open the link of step 3 again, also in a private window.

    **See:** it is refused (`This link has already been used`).

## Dusk on a phone

A person uses the [menu of a narrow window](components.md#narrow-windows) by touch and with a
screen reader.

### What you need

- A current iPhone or Android phone.
- A deployment that the phone reaches over `https`, with a person who can sign in on it, and at
  least one record in the inventory. See [the image](image.md#run).

### Steps

1. Sign in on the phone.
2. Press the menu button at the top left and choose **Registers**.
3. Open a record and close it.
4. Swipe the table sideways until its last column shows.
5. Turn VoiceOver or TalkBack on, find the menu button, open the menu and close it with the same
   button.

### What you must see

- Each step works by touch, and no page moves sideways as a whole.
- The screen reader says `Menu`, that it is a button, and whether it is expanded.
