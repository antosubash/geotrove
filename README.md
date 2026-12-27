# Geotrove

An open-source platform to keep, control and show public and private GIS data in one place. It is written in Rust: a [Laravel for Rust](https://github.com/laravel/rust) app manages people and access, and moves and draws the data.

**Status:** early experiment. You can create an account and sign in. An owner can create a dataset, upload a file to it or import a record from Zenodo, and share it, also with people who have no account yet: they are invited by email. The owner sees who opened and downloaded it. Uploaded files are converted and shown on a map. The catalog searches the datasets a person may see by words, time, type and area. Scripts can create, upload, share and download datasets through an [API](docs/api.md) or the [command line tool](docs/cli.md), and AI assistants can do part of that. They can also find, describe and look at datasets through [MCP](docs/api.md#the-mcp-server). Do not use it for licensed or personal data.

- [Design](docs/design.md)
- [API for scripts and AI assistants](docs/api.md)
- [Command line tool](docs/cli.md)
- [Build plan for the first slice](docs/plans/thin-slice.md)

## Try it

You need Docker with Compose, on Linux or in Docker Desktop.

1. Copy `.env.example` to `.env` and fill in the empty settings. The comments there say how.
2. Run `docker compose up -d --build --wait`.
3. Open <http://localhost:8000> and register.
4. Emails are not sent by default. Find the link that confirms your address with `docker compose logs worker`.

`.env` holds only what the system needs to start. Everything that can change later is a setting, and a change needs no restart:

```sh
docker compose exec app geotrove settings:list
docker compose exec app geotrove settings:set upload_limit 2000000000
docker compose exec app geotrove settings:reset upload_limit
```

`geotrove feature:purge` without a name deletes all settings, so each goes back to its default.

`REGISTRATION`, `UPLOAD_MAX_BYTES`, `SCRATCH_MAX_BYTES`, `RESEND_API_KEY` and the variables that start with `MAIL_`, `INSTITUTE_`, `MICROSOFT_` or `OPENID_` in an older `.env` no longer have an effect. When you update such a system, set `open_registration`, `upload_limit`, `conversion_space`, `mail_password`, `mail_server`, `institute_client_secret` and `institute_sign_in` before you open it to others, or anyone can register.

To let only invited people create an account, set `open_registration` to `false`. Invite the first one with `docker compose exec app geotrove accounts:invite them@example.org`. Everyone else is invited when a dataset is shared with them. People with an institute account still get one by signing in, see below.

Administrators see all accounts, how much storage each one uses, and failed conversions. They can disable an account, which signs the person out at once. They do not see private datasets, not even their titles. Make the first administrator on the server, once the person has confirmed their email address: `docker compose exec app geotrove accounts:admin them@example.org`. Add `--remove` to take the role away. No page can do either.

Geotrove looks every few minutes for faults, and warns its administrators by email and on the administration screens: the disk is nearly full, a [backup](docs/backups.md) failed or is missing, conversions are stuck or fail because of the server, or emails cannot be sent. The last one shows on the screens only, so set up email and look there now and then. One fault gives one email a day at most, and another when it is over. The warnings name no dataset and no file. The settings `disk_warning` (percent of the disk that is free, 10), `backup_warning` (hours, 48) and `conversion_warning` (hours, 24) change the limits, and `false` turns one off. The disk that is measured holds the folder that the app shares with the converter. With Docker's volumes in their usual place, it also holds the database and the files. Warnings come from the `scheduler`: if it stops, the overview says so, but no email is sent.

To send real email, give the password for your mail server first, if it asks for one. The command asks for it, and it is stored encrypted. Then name the server and the sender, and send yourself a test:

```sh
docker compose exec app geotrove settings:set mail_password
docker compose exec app geotrove settings:set mail_server '{"host": "mail.example.org", "username": "geotrove", "from": "geotrove@example.org"}'
docker compose exec worker geotrove mail:test you@example.org
```

`encryption` is `starttls` (the default, port 587), `tls` (port 465) or `none` (port 25, only for a server on a network that nobody else is on). Add `port` for another port. A service such as Resend works through its own mail server: `smtp.resend.com`, with the user name `resend` and your key as the password.

If emails failed, `docker compose logs worker` says why. Once you have fixed the reason, `docker compose exec worker geotrove queue:retry all` sends them again. If your mail server's certificate comes from your institute's own authority, mount the authority's certificate into `worker` and set `SSL_CERT_FILE` to its path there.

To import from Zenodo, the server must reach `zenodo.org` directly on port 443. It does not use a proxy for this, because it could then not check where the name leads.

If `convert` does not become healthy, the system does not let ordinary programs make sandboxes. Ubuntu 23.10 and later block this. `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0` allows it until the next restart, for every program on the machine.

## Institute sign-in

Staff can sign in with the account they have at the institute. Until it is set up, people use an email address and a password only. The first sign-in makes an account, also for guests of the institute's system, and also when `open_registration` is `false`. The button on the sign-in page is there once both settings below are set, without a restart; `name` is what it says. To turn it off again, reset `institute_sign_in`. The callback address to register at the provider is your `APP_URL` followed by `/auth/microsoft/callback` or `/auth/openid/callback`.

**Who is staff** depends only on `staff_claim`, never on the email address. It names a claim and its value, such as `roles=staff`. Give that claim to employees only, because such systems often hold guests and partners too. Nobody may be able to change it in their own profile. A claim may be a text, a list, a number, or true or false. Being staff lasts 30 days, and each sign-in through the institute renews or ends it.

**Do not change the system later** without planning for it. Reset `institute_sign_in` first, so that the secret of one system never goes to the other. Accounts are linked by the ids of the system they came from. After a change from one system to the other, linked people can no longer sign in through the institute. If the `openid` addresses point to another system that gives out the same ids, a person there opens the account of someone else.

**Microsoft Entra ID**

1. Register an app for accounts in your organisation only. Add the callback address as a **Web** redirect URI and make a client secret.
2. Under **Token configuration**, add the optional claims `email` and `xms_edov` to the ID token. Without `xms_edov`, every address counts as unconfirmed.
3. Under **App roles**, make a role with the value `staff` and assign it to the employees. Assigning it to a group needs a paid plan (Entra ID P1 or P2).
4. Give the client secret, which is stored encrypted, and then the rest. `tenant` must be your organisation's id.

   ```sh
   docker compose exec app geotrove settings:set institute_client_secret
   docker compose exec app geotrove settings:set institute_sign_in '{"system": {"microsoft": {"tenant": "11111111-2222-3333-4444-555555555555"}}, "client_id": "…", "name": "Example Institute", "staff_claim": "roles=staff"}'
   ```

**Keycloak and other systems with OpenID Connect**

1. Make a confidential client with the standard flow and the callback address.
2. Make the staff mark part of the user info. In Keycloak, give the client a mapper of the type **User Realm Role** with the claim name `roles`, and turn on **Multivalued** and **Add to userinfo**.
3. Make sure that only the system itself can mark an address as confirmed (`email_verified`), and that it does so for all staff. A confirmed address opens the account that already has it. Someone whose address is not confirmed there can lose the link between the two accounts, and then stop being staff.
4. Give the client secret as above, and then the rest:

   ```sh
   docker compose exec app geotrove settings:set institute_sign_in '{"system": {"openid": {"authorize_url": "https://…/auth", "token_url": "https://…/token", "user_url": "https://…/userinfo"}}, "client_id": "…", "name": "Example Institute", "staff_claim": "roles=staff"}'
   ```

   For Keycloak, the three addresses end in `/protocol/openid-connect/auth`, `/token` and `/userinfo`. They must start with `https://`. For tests, `http://localhost` works too, but in Docker that is the container of the app itself.

## Back up

`bash scripts/backup.sh DIR` backs up a running system, and `bash scripts/restore.sh DIR` restores it into an empty one. [Backups](docs/backups.md) says how to run and protect them.

## Contributing and security

[Contributing](CONTRIBUTING.md) says how to help. Report a security hole in private, as the [security policy](SECURITY.md) says.

## Licence

[Apache 2.0](LICENSE). The app started from Laravel's [starter kits](app/LICENSE-laravel.md) (MIT). The files in `tests/data/` keep [their own licences](tests/data/README.md#sources-and-licences).
