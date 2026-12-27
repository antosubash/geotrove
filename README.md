# Geotrove

An open-source platform to keep, control and show public and private GIS data in one place. It is written in Rust: a [Laravel for Rust](https://github.com/laravel/rust) app manages people and access, and moves and draws the data.

**Status:** early experiment. You can create an account and sign in. An owner can create a dataset, upload a file to it and share it, also with people who have no account yet: they are invited by email. Uploaded files are not converted yet, and there is no map yet. Do not use it for licensed or personal data.

- [Design](docs/design.md)
- [Build plan for the first slice](docs/plans/thin-slice.md)

## Try it

You need Docker with Compose, on Linux or in Docker Desktop.

1. Copy `.env.example` to `.env` and fill in the empty settings. The comments there say how.
2. Run `docker compose up -d --build --wait`.
3. Open <http://localhost:8000> and register.
4. Emails are not sent by default. Find the link that confirms your address with `docker compose logs worker`.

To let only invited people create an account, set `REGISTRATION=invited` in `.env` and start the system again. Invite the first one with `docker compose exec app geotrove accounts:invite them@example.org`. Everyone else is invited when a dataset is shared with them.

If `convert` does not become healthy, the system does not let ordinary programs make sandboxes. Ubuntu 23.10 and later block this. `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0` allows it until the next restart, for every program on the machine.

## Licence

[Apache 2.0](LICENSE). The app started from Laravel's [starter kits](app/LICENSE-laravel.md) (MIT). The files in `tests/data/` keep [their own licences](tests/data/README.md#sources-and-licences).
