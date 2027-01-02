# Invitations

**Settings, Invitations** is where a person with `invite_person` invites others: an email address,
a name if wanted, and a role. The role is kept with the invitation and is not given yet.

## The link

An invitation lasts 3 days, works once and belongs to one email address.

- With a [mail server](configuration.md) set, the identity provider mails the link.
- Without one, the page shows the command that whoever runs the server runs on the host:
  `dusk invite <address>`. It prints the link and waits for the person, as for the
  [first administrator](image.md#invite-the-first-administrator). The link lasts 3 days from then,
  and the page shows that time.

The same command also works with a mail server set, when a mail does not arrive. No mail is sent
then. An expired invitation is sent again in the settings first.

## Send again and remove

- **Resend**, or **Show command** after it without a mail server, is offered for an expired
  invitation only. It gives a new time and a new link, and the old link stops working.
- There is no revoke. **Remove** deletes the invited person, their account at the identity
  provider included, so their link stops working. The address can be invited again.

## Who may

The server checks at every request. Seeing, inviting, sending again and removing take
`invite_person`. Inviting or sending again with the role `administrator` also takes
`invite_administrator` and a [recent sign in](sign-in.md#recent-sign-in).

An address that has an open invitation or that belongs to a person is refused.

## The requests

A change is taken only from a page of Dusk. Without a session every request answers 401, and for
lack of a capability 403, as [refusals](refusals.md) says.

| Request | Does | Answers |
|---|---|---|
| `GET /api/invitations` | lists the open invitations | 200 with `mail`, the `roles` to choose from, the `default_role` and `invitations` |
| `POST /api/invitations` with `{"email":…,"name":…,"role":…}` | invites; `name` may be left out | 200 with `command`, which is `null` when the link was mailed. 422 `email_invalid`, `name_too_long` or `role_unknown`, 409 `address_taken` |
| `POST /api/invitations/{id}/resend` | sends an expired invitation again | 200 as above, 409 `not_expired` or `address_taken` |
| `DELETE /api/invitations/{id}` | removes the invited person | 204 |

The words in the answers are the value of `reason`. A body that cannot be read answers 400, 415 or
422 with a line of text, an invitation that is not open 404, and 503 means that it could not be
done now: nothing was changed, except that the link of a removed or expired invitation may already
have stopped working.

Each change is a [security event](security-events.md).
