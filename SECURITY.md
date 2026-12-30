# Security

Geotrove keeps data that is not meant for everyone, so please report a security hole in private.

## Report a problem

Use [Report a vulnerability](https://github.com/antosubash/geotrove/security/advisories/new) on the Security tab. Only you and the people who maintain the repository can read the report. You need a GitHub account.

Do not put the details in a public issue, pull request or discussion. If there is no way to report in private, open an issue that only asks the maintainer for one.

Say what someone could see or do that they should not, how to repeat it, and which commit you tried. Use your own installation and the test data in `tests/data/`, and do not touch other people's data.

## What to expect

Geotrove is an early experiment, so fixes go to `main` only and reach a release with the next one. There is no reward for reports, and no promised time for an answer.

## What counts

Anything that breaks a rule under "Rules that must hold" in [AGENTS.md](AGENTS.md#rules-that-must-hold), for example:

- seeing, changing or finding a dataset without access to it,
- taking over an account, a session or an access token,
- getting out of the converter's sandbox with an uploaded file.
