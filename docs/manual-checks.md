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
