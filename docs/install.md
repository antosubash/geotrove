# Install on a server

This sets up Geotrove on one Linux server, with HTTPS. [Caddy](https://caddyserver.com) stands in front, gets the certificate and passes requests on. Geotrove is an early experiment, so do not use it for licensed or personal data.

## What you need

- A server with Ubuntu 24.04 or another current Linux. Large files were [measured](large-file-results.md) with 4 cores and 16 GB of memory.
- Enough disk. Each upload is stored twice, the original and a copy for the map, and converting a 1 GB file can need 10 GB for a while. The converter's image takes about 1.5 GB, because it holds the models that find faces and number plates in photos.
- About 3 GB of free memory while photos are searched for faces and number plates. One photo takes about 15 seconds with 4 cores.
- A domain name, such as `geotrove.example.org`, that points to the server.
- Ports 80 and 443 open to everyone, so that Caddy can get its certificate. For a server that only your institute's network can reach, Caddy needs [another way](https://caddyserver.com/docs/automatic-https). Besides your own SSH, no other port needs to be open.
- [Docker Engine with Compose](https://docs.docker.com/engine/install/), Git and [Caddy](https://caddyserver.com/docs/install).

The commands below, and the backup script, run `docker` without `sudo`. Add your user to the `docker` group, which gives it full control of the server, with `sudo usermod -aG docker "$USER"`, and sign in again.

## Prepare the server

The converter opens every upload in a sandbox of its own. Ubuntu 23.10 and later block ordinary programs from making one, so allow it. This applies to every program on the server.

```sh
echo 'kernel.apparmor_restrict_unprivileged_userns=0' | sudo tee /etc/sysctl.d/60-geotrove.conf
sudo sysctl --system
```

## Get Geotrove

```sh
sudo git clone https://github.com/antosubash/geotrove.git /srv/geotrove
sudo chown -R "$USER" /srv/geotrove
cd /srv/geotrove
cp .env.example .env
chmod 600 .env
```

In `.env`, fill in these. The three secrets must be different from each other.

| Name | Value |
| --- | --- |
| `APP_KEY` | the output of `echo "base64:$(openssl rand -base64 32)"` |
| `DB_PASSWORD` | the output of `openssl rand -hex 24` |
| `STORAGE_SECRET_KEY` | the output of `openssl rand -hex 24` |
| `APP_URL` | `https://geotrove.example.org`, with your name |
| `TRUSTED_PROXIES` | `*` |

Keep a copy of `.env` somewhere safe, such as a password manager. A [backup](backups.md) does not hold it.

`TRUSTED_PROXIES=*` tells the app to believe Caddy about who is asking. This is safe because the app's port answers the server itself only. Do not open port 8000 to others.

## Start it

```sh
docker compose up -d --build --wait
```

The first build takes a while, about 10 minutes on 4 cores. If `convert` does not become healthy, see "Prepare the server".

Only invited people, and staff with an [institute sign-in](../README.md#institute-sign-in), can get an account. An administrator can open registration to everyone on the settings page.

### Ready-made images

Instead of building, you can run the images of a [release](https://github.com/antosubash/geotrove/releases), for x86-64 servers. Until that page lists one, build as below. Add these two lines to `.env`, with the number of the release:

```
COMPOSE_FILE=docker-compose.yml:docker-compose.images.yml
GEOTROVE_VERSION=0.0.1
```

Then, in place of the build command above, get the images, move the clone to the commit they were built from, and start them. The clone holds the Compose files and the backup scripts, which must fit the images.

```sh
docker compose pull &&
git fetch &&
git checkout "$(docker image inspect --format '{{index .Config.Labels "org.opencontainers.image.revision"}}' ghcr.io/antosubash/geotrove-app:0.0.1)" &&
docker compose up -d --wait
```

## Add HTTPS

```sh
sudo cp docs/examples/Caddyfile /etc/caddy/Caddyfile
sudo nano /etc/caddy/Caddyfile   # put your name in place of geotrove.example.org
sudo systemctl reload caddy
```

This replaces the file that came with Caddy. If Caddy already serves other sites, add the site to your file instead, and put the `log` part into the block without a name at the top, which a file may have only once. Open `https://geotrove.example.org`; Geotrove should show.

Another web server works too, if it does what the [example](examples/Caddyfile) does: it passes on the `Host` that the visitor asked for, sets `X-Forwarded-For` and `X-Forwarded-Proto` itself, allows request bodies of at least 100 MB, and keeps what follows the `?` and the `Referer` header out of its logs.

## Send email

Geotrove sends the links that confirm an address, reset a password and invite people. It also tells people about datasets that are shared with them, and owners about files that are ready or have failed. Set up your mail server as the [README](../README.md#try-it) says, and send a test.

Until you do, each email is written to `docker compose logs worker` instead. Anyone who can read that log can use the links in it, and reads the names of private datasets and files. Originals of checked photos are not deleted either, because their owners have to be told before.

## Make the first administrator

1. Invite yourself: `docker compose exec app geotrove accounts:invite you@example.org`
2. Open the link in the email, or in the worker's log, and create your account.
3. Make it an administrator: `docker compose exec app geotrove accounts:admin you@example.org`

## Say whom to ask

The help page links to the user guide. To also say there, and beside the form that reports a photo, whom to ask at your institute, an administrator fills in **Help contact** on the settings page. Or, on the server:

```sh
docker compose exec app geotrove settings:set help_contact 'Write to data@example.org.'
```

## Write your privacy notice

The page `/privacy` says which personal data Geotrove stores. Who is responsible, why you process the data and for how long you keep it is for your institute to say. The [sample privacy notice](privacy-notice.md), in English and German, is a start. Have it checked before you use it.

## Let AI draft descriptions

A language model can draft the title, the description and the keywords of a dataset. This is off until you name a provider, and nothing is sent anywhere before. People see the button **Draft with AI** where they edit the details, with what is sent and to whom. Nothing is stored until they accept a draft and save.

**A model on your own server** keeps everything in the institute. It has to speak OpenAI's protocol, as [Ollama](https://ollama.com) and vLLM do. Start it where the container `app` can reach it and the internet cannot, then name it:

```sh
docker compose exec app geotrove settings:set ai_provider compatible
docker compose exec app geotrove settings:set ai_address http://ollama:11434/v1
docker compose exec app geotrove settings:set ai_model qwen3:8b
docker compose exec app geotrove settings:set ai_in_house true
```

Here `ollama` is a container in the same Docker network, and `qwen3:8b` a model that it already has. Without `https://`, the address must be a private one or a name without a dot. If the server wants a key, set `ai_key` too. Turn on `ai_in_house` only if nothing leaves the institute: people can then use AI for every dataset that they may edit. The server must answer at this address itself, and not send the app on to another one.

**A provider outside** is `anthropic`, `openai` or `gemini`, and needs a key. The command asks for it, and it is stored encrypted:

```sh
docker compose exec app geotrove settings:set ai_provider anthropic
docker compose exec app geotrove settings:set ai_key
```

It learns only about datasets that everyone can open, or whose owner has switched on “AI assistants may read this”. It never gets rows, values, file names or people. Set `ai_model` for another model than the usual one. Say in your [privacy notice](#write-your-privacy-notice) which provider you use, and check what your contract with it says about the data.

Signed-in people can also ask the catalog a question in plain words. The provider then gets the question as typed, the types of data and the date of today, and nothing from the catalog.

Each person may ask for 50 drafts and questions in a row, which administrators change with `ai_requests_per_day` on the settings page. A new `ai_provider` or `ai_address` removes `ai_key` and turns off `ai_in_house`, and a new provider also removes `ai_model`, so that nobody gets the key or the private data meant for another. So set those two first. If drafts or questions fail, `docker compose logs app` says why. To turn the feature off, run `docker compose exec app geotrove settings:reset ai_provider`.

## Back up

Set up [backups](backups.md) before anyone uploads data, and copy them to another machine. First make the folder, and the log for the nightly run, which your user cannot create by itself:

```sh
sudo install -d -m 700 -o "$USER" /srv/geotrove-backup
sudo install -m 600 -o "$USER" /dev/null /var/log/geotrove-backup.log
```

## Update

First back up, and look at what is coming:

```sh
cd /srv/geotrove
bash scripts/backup.sh /srv/geotrove-backup
git fetch
git diff HEAD..origin/main -- docs/install.md docs/examples/Caddyfile .env.example
```

Go on only if the backup finished. Make the changes that the difference asks for, then update:

```sh
git pull && docker compose up -d --build --wait
```

With [ready-made images](#ready-made-images), do not run `git pull`. Change `GEOTROVE_VERSION` in `.env` and run the four commands there, with the new number.

The database is brought up to date on the way, and the data stays. Geotrove is not reachable for a short time while the services restart.

A system from before registration was closed by default may still let anyone register. `docker compose exec app geotrove settings:list` shows it at `open_registration`, and `settings:set open_registration false` closes it.

There is no way back in place. To return to an older version, [restore](backups.md#restore) the backup into a new system that runs it.
