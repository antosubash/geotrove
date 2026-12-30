<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/brand/logo-dark.svg">
    <img src="docs/brand/logo-light.svg" alt="Geotrove" height="56">
  </picture>
</h1>

An open-source platform to keep, control and show public and private GIS data in one place. It is written in Rust: a [Laravel for Rust](https://github.com/laravel/rust) app manages people and access, and moves and draws the data.

**Status:** early experiment. Invited people can create an account, sign in, change their name, email address and password, turn on two-step sign-in, and close their account. An owner can create a dataset, upload a file to it or import a record from Zenodo, and share it, also with people who have no account yet: they are invited by email. People with an account get an email too, unless they turn that off. Projects open datasets to their members, and an owner can make a dataset public, or let everyone find it and ask for access. The owner sees who opened and downloaded it, and how often in each month. Uploaded files, also NetCDF, are converted and shown on a map. The catalog searches the datasets a person may see by words, time, type and area. Scripts can create, upload, share and download datasets through an [API](docs/api.md) or the [command line tool](docs/cli.md), and AI assistants can do part of that. They can also find, describe, look at, create and edit datasets through [MCP](docs/api.md#the-mcp-server), and propose to share or delete them, which a person then confirms. Do not use it for licensed or personal data.

- [Install on a server](docs/install.md)
- [Design](docs/design.md)
- [User guide](docs/guide.md)
- [API for scripts and AI assistants](docs/api.md)
- [Command line tool](docs/cli.md)
- [Logo, colours and type](docs/brand.md)
- [Build plan for the first slice](docs/plans/thin-slice.md)

## Try it

This runs Geotrove on your own machine. For a server that others use, follow [Install on a server](docs/install.md).

You need Docker with Compose, on Linux or in Docker Desktop.

1. Copy `.env.example` to `.env` and fill in the empty settings. The comments there say how.
2. Run `docker compose up -d --build --wait`. The system then runs at <http://localhost:8000>.
3. Only invited people get an account. Invite yourself: `docker compose exec app geotrove accounts:invite you@example.org`.
4. Emails are not sent by default. Find the link of the invitation with `docker compose logs worker`, open it, and choose a name and a password.
5. Make yourself an administrator: `docker compose exec app geotrove accounts:admin you@example.org`.

`.env` holds only what is fixed while the system runs, such as `DB_MAX_CONNECTIONS`, the most database connections of the app: 20 by default, and no more than 30. A change there needs `docker compose up -d`. Everything that can change later is a setting, and a change needs no restart:

```sh
docker compose exec app geotrove settings:list
docker compose exec app geotrove settings:set upload_limit 2000000000
docker compose exec app geotrove settings:reset upload_limit
```

Two settings limit what one network address may ask for in a minute without a confirmed account: `guest_tiles` for map tiles and photos, 6000 by default, and `guest_downloads` for downloads, 60 by default. The [public list of photos](docs/guide/photos.md#show-public-photos-on-another-map) counts as a download and its photos as photos, also for people with an account. All people behind one address, such as those of an institute or a classroom, share these. Count about 150 tiles a minute for each person who moves a map at the same time: 6000 fits some 40 of them, and `geotrove settings:set guest_tiles 30000` some 200. The limit protects the server from one address that asks without end, so do not set it far higher than you need. A system that was set up before keeps the number it had, 1200 unless it was changed, until you set it. If a web server stands in front, `TRUSTED_PROXIES` must name it, or all guests share one limit.

The setting `messages_per_day` holds how many messages each person may send to owners of datasets in a row, 10 by default. `access_requests_per_day` does the same for requests for access to a dataset, 20 by default, and `guest_access_requests_per_day` for one network address without a confirmed account, 5 by default. `reports_per_day` does the same for reports about photos, 20 by default, and `guest_reports_per_day` for one network address without a confirmed account, 5 by default. The allowance fills up again over a day.

`geotrove feature:purge` without a name deletes all settings, so each goes back to its default.

`REGISTRATION`, `UPLOAD_MAX_BYTES`, `SCRATCH_MAX_BYTES`, `RESEND_API_KEY` and the variables that start with `MAIL_`, `INSTITUTE_`, `MICROSOFT_` or `OPENID_` in an older `.env` no longer have an effect. When you update such a system, set `open_registration`, `upload_limit`, `conversion_space`, `mail_password`, `mail_server` and the settings of the institute sign-in before you open it to others.

Administrators can also show the name and logo of your own institute below those of Geotrove, in the menu, on the start, sign-in and error pages, and in emails: `institute_name` and `institute_logo` on the settings page. The logo is a PNG or JPEG picture of at most 2 MB and 4,000 pixels on each side.

The page `/privacy` tells everyone which personal data Geotrove stores. It says nothing about what your institute does with the data, so write that yourself: who is responsible, how to reach them, and how long you keep the access log and the backups. The [sample privacy notice](docs/privacy-notice.md), in English and German, is a start. An administrator puts the text into `privacy_notice` on the settings page. On the server, `docker compose exec app geotrove settings:set privacy_notice "$(cat notice.txt)"` does the same.

Without a setting, people may store as much as they like. `settings:set storage_limit 50000000000` gives each person 50 GB. Originals, attachments, map copies, attribute tables, photos and withdrawn versions count. So do the originals of failed conversions, except for archives of photos, which are deleted. Uploads and imports that are still running count too. What an editor uploads counts for the owner of the dataset. Whoever has no room left cannot add files, but keeps what is there. Deleting a dataset makes room, and so does giving up an unfinished upload on its page. Map copies, attribute tables and the photos of an archive are only measured once they are made, so they can take a person over the limit.

Only invited people can create an account, unless an administrator turns on `open_registration`. People are invited when a dataset is shared with them, or on the server with `accounts:invite`. People with an institute account get one by signing in, see below.

Before this was the default, anyone could register. A system that already ran then may have stored the old default, and stays as it is. Look at `open_registration` with `settings:list` before and after the update, and set it to `true` or `false` as you want it.

Administrators see all accounts, how much storage each one uses, and failed conversions. They can disable an account, which signs the person out at once, and give an account a storage limit of its own. They can also change the settings `open_registration`, `require_two_step`, `upload_limit`, `storage_limit`, `conversion_space`, `leftovers_days`, `help_contact`, `privacy_notice`, `institute_name`, `institute_logo` and the limits of the warnings on a page; all others can only be changed with the command. They do not see private datasets, not even their titles. Make the first administrator on the server, once the person has confirmed their email address: `docker compose exec app geotrove accounts:admin them@example.org`. Add `--remove` to take the role away. No page can do either.

To make everyone with a password use two-step sign-in, turn on `require_two_step`. It takes effect at once, also for people who are signed in. Uploads and maps that they have open say so. Until they have set it up, they can open no other page but the help and the one about privacy, and their access tokens get 403. The same tokens work again afterwards, but scripts stop in the meantime, so tell people beforehand. A download that is already running goes on. People who have only an institute account and no password here are not asked: the institute decides about its own second step. If someone had registered with their address before without confirming it, the account has a password that nobody knows. Those people are asked, and first choose a new password with “Forgot password?”, so email has to work. On the page, administrators with a password can turn it on only once they use two-step sign-in themselves. If no administrator can get in, `docker compose exec app geotrove settings:reset require_two_step` turns it off.

Administrators also make groups, which owners can share with, and choose who is in them, but cannot add themselves. The owner of each dataset that a group can open sees such a change in the access log. When someone in the group opens the dataset, the log says which administrator added them.

To have someone look at each dataset, map, story and dashboard before everyone gets it, make a group for these people and name it: `docker compose exec app geotrove settings:set reviewers 'Data stewards'`. From then on a dataset becomes public, or can be found by everyone, only after one of them has approved it, and so does each new version of it. A map, a story or a dashboard is published in a public project in the same way. Whatever everyone can open already stays open. Administrators in the group cannot review. Without anyone who can, nothing new goes to everyone, and administrators get a warning. Only the server can change this setting, because the people in the group see data before it is public.

When someone leaves, an administrator gives their datasets to a new owner, one at a time and by the address of the dataset, but cannot take one. The old and the new owner get an email with the name of the administrator.

When an administrator must look at a private dataset, for example because its owner asks for help, they open it for one hour, by its address and with a reason. They can then see and download it, but not change it. Its owner gets an email with the name and the reason, and the access log also shows what was opened and downloaded. Collections of photos cannot be opened this way.

Someone who uses two-step sign-in and has lost both their phone and their recovery codes needs your help. Once you are sure who is asking, run `docker compose exec app geotrove accounts:two-step-off them@example.org`. It also signs them out in every browser. Their access tokens go on until they end them, so if the phone was stolen, ask them to do that on the tokens page.

Geotrove looks every few minutes for faults, and warns its administrators by email and on the administration screens: the disk is nearly full, a [backup](docs/backups.md) failed or is missing, conversions are stuck or fail because of the server, nobody can review although the setting `reviewers` asks for that, or emails cannot be sent. The last one shows on the screens only, so set up email and look there now and then. One fault gives one email a day at most, and another when it is over. The warnings name no dataset and no file. The settings `disk_warning` (percent of the disk that is free, 10), `backup_warning` (hours, 48) and `conversion_warning` (hours, 24) change the limits, on the settings page or with `settings:set`, and `false` turns one off. The disk that is measured holds the folder that the app shares with the converter. With Docker's volumes in their usual place, it also holds the database and the files. Warnings come from the `scheduler`: if it stops, the overview says so, but no email is sent.

To send real email, give the password for your mail server first, if it asks for one. The command asks for it, and it is stored encrypted. Then name the server and the sender, and send yourself a test:

```sh
docker compose exec app geotrove settings:set mail_password
docker compose exec app geotrove settings:set mail_server '{"host": "mail.example.org", "username": "geotrove", "from": "geotrove@example.org"}'
docker compose exec worker geotrove mail:test you@example.org
```

`encryption` is `starttls` (the default, port 587), `tls` (port 465) or `none` (port 25, only for a server on a network that nobody else is on). Add `port` for another port. A service such as Resend works through its own mail server: `smtp.resend.com`, with the user name `resend` and your key as the password.

If emails failed, `docker compose logs worker` says why. Once you have fixed the reason, `docker compose exec worker geotrove queue:retry all` sends them again. Failed emails and other failed work are removed after 30 days, and so are invitations that were used or have run out and requests for access that ended without an answer, because they hold personal data. The kept answers of charts that nobody has read for as long go too. The name and address of someone who asked for access without an account go 30 days after the answer, or later with a longer time. The setting `leftovers_days` changes that time. If your mail server's certificate comes from your institute's own authority, mount the authority's certificate into `worker` and set `SSL_CERT_FILE` to its path there.

To import from Zenodo, the server must reach `zenodo.org` directly on port 443. It does not use a proxy for this, because it could then not check where the name leads.

If `convert` does not become healthy, the system does not let ordinary programs make sandboxes. Ubuntu 23.10 and later block this. `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0` allows it until the next restart, for every program on the machine.

## Institute sign-in

Staff can sign in with the account they have at the institute. Until it is set up, people use an email address and a password only. The first sign-in makes an account, also for guests of the institute's system, and also when `open_registration` is off.

Microsoft, Google and one other OpenID Connect system can be on at the same time, each with its own button on the sign-in page:

| System | Settings | Callback address to register there, after your `APP_URL` |
| --- | --- | --- |
| Microsoft Entra ID | `microsoft_sign_in`, `microsoft_client_secret` | `/auth/microsoft/callback` |
| Google Workspace | `google_sign_in`, `google_client_secret` | `/auth/google/callback` |
| Keycloak and others | `openid_sign_in`, `openid_client_secret` | `/auth/openid/callback` |

A button is there once both settings of its system are set, without a restart. It says `Microsoft` or `Google`, or what you give as `name`. Give one for `openid_sign_in`, so that people know which account it means. To turn a system off, reset its `…_sign_in`.

**An account belongs to one system,** the first one that its owner signs in through. If they try another that confirms the same email address, the sign-in page names the right button. With another address, they get a second account. All systems must be ones that you trust to confirm email addresses.

**Who is staff** never depends on the email address. `staff_claim` says who becomes staff by signing in. It names a claim and its value, such as `roles=staff`. Give that claim to employees only, because such systems often hold guests and partners too. Nobody may be able to change it in their own profile. A claim may be a text, a list, a number, or true or false. This lasts 30 days, and each sign-in through the institute renews or ends it.

Staff can find and open every dataset that its owner opened to all staff, unless its project keeps it to fewer people. For a person who cannot sign in through the institute, an administrator can say on the server how many days they count as staff, at most 366: `docker compose exec app geotrove accounts:staff them@example.org --days 90`. With `--days 0`, that ends at once. Signing in through the institute does not change it, so someone who loses the claim stays staff until these days are over.

**Do not replace a system later** without planning for it. Accounts are linked by the ids of the system they came from. Once it is off, its people can no longer sign in through the institute, also not through another system. If the `openid_sign_in` addresses point to another system that gives out the same ids, a person there opens the account of someone else. Reset `openid_sign_in` before such a change, so that the secret of one system never goes to the other.

**Microsoft Entra ID**

1. Register an app for accounts in your organisation only. Add the callback address as a **Web** redirect URI and make a client secret.
2. Under **Token configuration**, add the optional claims `email` and `xms_edov` to the ID token. Without `xms_edov`, every address counts as unconfirmed.
3. Under **App roles**, make a role with the value `staff` and assign it to the employees. Assigning it to a group needs a paid plan (Entra ID P1 or P2).
4. Give the client secret, which is stored encrypted, and then the rest. `tenant` must be your organisation's id.

   ```sh
   docker compose exec app geotrove settings:set microsoft_client_secret
   docker compose exec app geotrove settings:set microsoft_sign_in '{"tenant": "11111111-2222-3333-4444-555555555555", "client_id": "…", "staff_claim": "roles=staff"}'
   ```

**Google Workspace**

1. In the Google Cloud console, choose **Internal** as the audience of the consent screen, and make an OAuth client of the type **Web application** with the callback address.
2. Give `google_client_secret` as above, and then the rest. `domain` is your organisation's domain, as Google sends it in the claim `hd`. Personal Google accounts and those of other domains are refused.

   ```sh
   docker compose exec app geotrove settings:set google_sign_in '{"domain": "example.org", "client_id": "…", "staff_claim": "hd=example.org"}'
   ```

   Google does not send roles or groups. `hd=example.org` makes everyone with an account in the domain staff; write the domain in lower case there. If guests or partners have accounts there too, leave out `staff_claim`.

**Keycloak and other systems with OpenID Connect**

1. Make a confidential client with the standard flow and the callback address.
2. Make the staff mark part of the user info or the ID token. If both hold it, the user info counts. In Keycloak, give the client a mapper of the type **User Realm Role** with the claim name `roles`, and turn on **Multivalued** and **Add to userinfo**.
3. Make sure that only the system itself can mark an address as confirmed (`email_verified`), and that it does so for all staff. A confirmed address opens the account that already has it. Someone whose address is not confirmed there can lose the link between the two accounts, and then stop being staff.
4. Give `openid_client_secret` as above, and then the rest:

   ```sh
   docker compose exec app geotrove settings:set openid_sign_in '{"authorize_url": "https://…/auth", "token_url": "https://…/token", "user_url": "https://…/userinfo", "client_id": "…", "name": "Example Institute", "staff_claim": "roles=staff"}'
   ```

   For Keycloak, the three addresses end in `/protocol/openid-connect/auth`, `/token` and `/userinfo`. They must start with `https://`. For tests, `http://localhost` works too, but in Docker that is the container of the app itself.

## Back up

`bash scripts/backup.sh DIR` backs up a running system, and `bash scripts/restore.sh DIR` restores it into an empty one. [Backups](docs/backups.md) says how to run and protect them.

## Contributing and security

[Contributing](CONTRIBUTING.md) says how to help. Report a security hole in private, as the [security policy](SECURITY.md) says.

## Licence

[Apache 2.0](LICENSE). The app started from Laravel's [starter kits](app/LICENSE-laravel.md) (MIT). The files in `tests/data/` keep [their own licences](tests/data/README.md#sources-and-licences).
