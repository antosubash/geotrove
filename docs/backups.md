# Backups

Two scripts back up a `docker compose` system and restore it. They run on Linux, on the machine that runs Geotrove.

## Back up

```sh
bash scripts/backup.sh /srv/geotrove-backup
```

The system can stay in use. The script dumps the database first and then copies the stored files. Give the script a folder of its own, because it makes the folder readable by you alone. Use the same folder every time: files never change, so only new ones are copied. The folder holds one dump, the newest. To go back to older days, keep copies of the folder, or of `database.dump`, `database.sha256` and `deleted.txt` together. To restore an older day, put those three back into the folder and leave its `deletions.tsv` and `photo-deletions.tsv` as they are.

The script fails, and keeps the last backup as it was, when a file that a finished version needs is not in the storage, or has changed there. It names the file.

The first backup into an old folder after a restore fetches every file again to compare it, so it needs free space for a second copy of them. A new folder avoids that.

An upload that is not finished is not in the backup. After a restore, its owner uploads it again, and the daily clean-up removes what is left of the old one. An archive of photos that was still being converted is not in the backup either: it shows as failed after a restore, and its owner uploads it again. People sign in again after a restore, and create their access tokens again. Otherwise a token that someone ended after the backup would work again. The settings come back too, in place of any made in the new system.

The backup folder can hold files that the database of its dump does not know: of an upload or import that began while the backup ran, of an import that failed, and of photos whose storing then failed or was repeated. They stay in the folder, but a restore does not bring them back.

## Protect them

**A backup holds everything, private data included.** It has every file as it was uploaded, and a database with names, email addresses and password hashes. Only the secrets among the settings, those of two-step sign-in and waiting emails in it are encrypted.

- The script makes the folder and its files readable by you alone, also a folder that was there before. Keep it that way.
- Keep a copy on another machine, so that one failure does not take both. Encrypt it on the way and where it lies.
- Treat access to a backup as access to every dataset in it.
- **Removed data stays in a backup.** The original of a photo that was checked 30 days ago, and the files of a dataset or a photo that is deleted in Geotrove remain in the folder, also in older copies of it. To get rid of them, delete the folder and its copies, and make a new backup.
- **Closed accounts stay in a backup too.** An older one brings back the account with its password and its access. After a restore, ask the person to close it again.

`.env` is not in the backup. Keep a copy of it apart from the backups, such as in a password manager. It holds the keys of the system. Secrets among the settings, such as the password for the mail server, are encrypted in the backup with `APP_KEY`. Restored with another `APP_KEY`, they have to be set again.

The secrets of two-step sign-in are encrypted with it too. After a restore with another `APP_KEY`, people who use it cannot log in, and pages that name them fail. The restore below therefore ends with a command that turns two-step sign-in off for everyone, and people set it up again.

## Run it on a schedule

For example, every night at 2, with `crontab -e`:

```cron
0 2 * * * cd /srv/geotrove && bash scripts/backup.sh /srv/geotrove-backup >>/var/log/geotrove-backup.log 2>&1
```

Geotrove warns its administrators, by email and on the administration screens, when a backup fails, and when none has finished for 48 hours. The setting `backup_warning` changes the hours, and `false` leaves only the warning about failures, for example if you back up the machine in another way:

```sh
docker compose exec app geotrove settings:set backup_warning false
```

A backup that was never restored may not work. This checks that nothing in one is missing or changed, without restoring it. It reads every file, and starts the database if it is not running:

```sh
bash scripts/restore.sh --check /srv/geotrove-backup
```

## Restore

A dataset or a photo that was deleted stays deleted, also if you restore a dump from before that. Each backup writes lists of everything ever deleted to `deletions.tsv` and `photo-deletions.tsv`, and restoring leaves out what is in them. Maps, stories and dashboards of that dump lose what they took from a deleted dataset at the next full hour; until then only their authors can still see it, in their drafts. An owner who has chosen to keep the originals of their photos since that dump has to choose it again, and before the next full hour, when old originals are deleted. **What was deleted after the last backup does come back,** because no list names it. If you know of such a dataset or photo, ask its owner to delete it again before others use the system.

Restoring needs an empty system. The script refuses one that runs or that already holds data, so it cannot replace a server that is in use.

1. On the new server, get the same or a newer version of Geotrove.
2. Put your copy of `.env` there, or fill in a new one as the [README](../README.md) says.
3. Run `bash scripts/restore.sh /srv/geotrove-backup`. Do not start the system first.
4. Run `docker compose up -d --build --wait`.
5. If `APP_KEY` is another one than before, run `docker compose exec app geotrove accounts:two-step-off --all`, and set the secrets among the settings again.
6. Sign in, open a dataset and download it.

If a restore breaks off, run it again.
