# Invitations

**Settings, Invitations** is where a person with `invite_person` invites others: an email address,
a name if wanted, and a role. The person gets that role when they [join](sign-in.md#joining). The
list shows the invitations that are open and those that were accepted, which read **Joined**. A
person invited without a name is listed by their email address.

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

## On the Overview

**Needs attention** on the Overview also says this, counted each time the page is opened:

| Entry | Shows to a person with | While | Its button opens |
|---|---|---|---|
| **No second administrator** | `invite_administrator` | fewer than two active people have the role `administrator` | Invitations, with the dialog to invite an administrator |
| **No second administrator yet** | `invite_administrator` | the same, and an invitation of an administrator is open | Invitations |
| **1 invitation has expired**, or their number | `invite_person` | the list here holds expired invitations | Invitations |

The page reads them from `GET /api/needs-attention`, which takes `invite_person`. It answers
`second_administrator`, which is `missing`, `invited` or `null`, and `expired_invitations`, a
number. A person without `invite_administrator` gets `null` for the first.

The address `/settings/invites?invite=<role>` opens the dialog with that role filled in, when the
person may invite with it.

## Limit to the organization's domains

**Settings, Organization** lists the organization's **Email domains** and holds the switch **Allow
invitations from these domains only**, which is on until someone turns it off.

While it is on, an address is refused with `Use a work address at <domains>` unless the part after
its `@` is one of the domains. A subdomain counts only when it is listed too. The limit is asked
for every new invitation and every new link: when inviting, when sending an expired invitation
again and by `dusk invite`. Only the first administrator is never limited. Until the
[organization is set up](organization.md) there are no domains and nothing is limited.

Changing the domains or the switch leaves the invitations that exist as they are: a link that was
mailed keeps working.

Turning the switch off asks for confirmation, and the Overview of an administrator then shows
**Invitations are not limited to your domains** until it is on again.

## Who may

The server checks at every request. Seeing, inviting, sending again and removing take
`invite_person`. Inviting or sending again with the role `administrator` also takes
`invite_administrator` and a [recent sign in](sign-in.md#recent-sign-in). Changing the domains or
the switch of the limit takes `manage_security`.

An address that has an open invitation or that belongs to a person is refused. A person who was
[removed](sign-in.md#remove-a-person) no longer holds their address, so it can be invited again.

## The requests

A change is taken only from a page of Dusk. Without a session every request answers 401, and for
lack of a capability 403, as [refusals](refusals.md) says.

| Request | Does | Answers |
|---|---|---|
| `GET /api/invitations` | lists the open and the accepted invitations | 200 with `mail`, the `roles` to choose from, the `default_role` and `invitations` |
| `POST /api/invitations` with `{"email":…,"name":…,"role":…}` | invites; `name` may be left out | 200 with `command`, which is `null` when the link was mailed. 422 `email_invalid`, `name_too_long`, `role_unknown` or `email_outside_domains` (with the `domains`), 409 `address_taken` |
| `POST /api/invitations/{id}/resend` | sends an expired invitation again | 200 as above, 409 `not_expired` or `address_taken`, 422 `email_outside_domains` |
| `DELETE /api/invitations/{id}` | removes the invited person | 204 |

The words in the answers are the value of `reason`. A body that cannot be read answers 400, 415 or
422 with a line of text, an invitation that is not open 404, and 503 means that it could not be
done now: nothing was changed, except that the link of a removed or expired invitation may already
have stopped working.

Each change is a [security event](security-events.md).
