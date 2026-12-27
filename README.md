# Geotrove

An open-source platform to keep, control and show public and private GIS data in one place. It is written in Rust: a [Laravel for Rust](https://github.com/laravel/rust) app manages people and access, and moves and draws the data.

**Status:** early experiment. You can create an account and sign in. An owner can create a dataset, upload a file to it and share it, also with people who have no account yet: they are invited by email. Uploaded files are converted for a map, but there is no map yet. Do not use it for licensed or personal data.

- [Design](docs/design.md)
- [Build plan for the first slice](docs/plans/thin-slice.md)

## Try it

You need Docker with Compose, on Linux or in Docker Desktop.

1. Copy `.env.example` to `.env` and fill in the empty settings. The comments there say how.
2. Run `docker compose up -d --build --wait`.
3. Open <http://localhost:8000> and register.
4. Emails are not sent by default. Find the link that confirms your address with `docker compose logs worker`.

`.env` holds what the system needs to start, and for now the values for email. The rest are settings, and a change needs no restart:

```sh
docker compose exec app geotrove settings:list
docker compose exec app geotrove settings:set upload_limit 2000000000
docker compose exec app geotrove settings:reset upload_limit
```

`geotrove feature:purge` without a name deletes all settings, so each goes back to its default.

`REGISTRATION`, `UPLOAD_MAX_BYTES` and `SCRATCH_MAX_BYTES` in an older `.env` no longer have an effect. When you update such a system, set `open_registration`, `upload_limit` and `conversion_space` before you open it to others, or anyone can register.

To let only invited people create an account, set `open_registration` to `false`. Invite the first one with `docker compose exec app geotrove accounts:invite them@example.org`. Everyone else is invited when a dataset is shared with them.

To send real email, set `MAIL_MAILER` in `.env` to `smtp` and fill in your mail server's settings, or to `resend`. The comments there say how. If a setting is missing or cannot be read, the system does not start, and `docker compose logs migrate` names it. Whether the server takes your email shows only when one is sent: register, then look at `docker compose logs worker`. Once you have fixed the reason for a failure, run `docker compose up -d` so that a changed `.env` takes effect. Then `docker compose exec worker geotrove queue:retry all` sends the failed emails again. If your mail server's certificate comes from your institute's own authority, mount the authority's certificate into `worker` and set `SSL_CERT_FILE` to its path there.

If `convert` does not become healthy, the system does not let ordinary programs make sandboxes. Ubuntu 23.10 and later block this. `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0` allows it until the next restart, for every program on the machine.

## Back up

`bash scripts/backup.sh DIR` backs up a running system, and `bash scripts/restore.sh DIR` restores it into an empty one. [Backups](docs/backups.md) says how to run and protect them.

## Licence

[Apache 2.0](LICENSE). The app started from Laravel's [starter kits](app/LICENSE-laravel.md) (MIT). The files in `tests/data/` keep [their own licences](tests/data/README.md#sources-and-licences).
