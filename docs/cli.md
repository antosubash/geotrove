# The command line tool

`geotrove` finds, uploads, downloads and shares datasets from a terminal. It uses the [API](api.md), so it can do what your token allows and nothing more.

## Install

Each [release](https://github.com/antosubash/geotrove/releases) has the program for Linux, macOS and Windows. Download the file for your system, unpack it and put `geotrove` into a folder that your shell searches. `SHA256SUMS` beside the files says what each one must hold.

| System | End of the file name |
| --- | --- |
| Linux, Intel or AMD | `x86_64-unknown-linux-gnu.tar.gz` |
| Linux, ARM | `aarch64-unknown-linux-gnu.tar.gz` |
| Mac with Apple silicon | `aarch64-apple-darwin.tar.gz` |
| Mac with Intel | `x86_64-apple-darwin.tar.gz` |
| Windows | `x86_64-pc-windows-msvc.zip` |

The programs are not signed, so macOS and Windows may warn before they first start one.

If the page lists no release, or for another system, install Rust and build it from a copy of this repository:

```sh
cargo install --path crates/cli --locked
```

## Log in

1. In the app, open **Access tokens** in the menu under your name and create a token. For an agent that runs commands for you, choose a token for an AI assistant.
2. Run `geotrove login https://geotrove.example.org` and paste the token when asked.

The address must use `https`, except for a server on your own machine. The token is kept in `geotrove/login.json` in your configuration folder (`~/.config`, or `%APPDATA%` on Windows). On Linux and macOS, only you can read it. `geotrove logout` removes it. A script can set `GEOTROVE_URL` and `GEOTROVE_TOKEN` instead.

## Use

```sh
geotrove list
geotrove show DATASET
geotrove upload snow.tif --title "Snow depth" --licence "CC BY 4.0" --wait
geotrove upload snow-2027.tif --dataset DATASET --note "Added the winter of 2027"
geotrove status VERSION
geotrove release VERSION
geotrove download DATASET --to snow.tif
geotrove edit DATASET --description "Measured every winter."
geotrove share DATASET ben@example.org --until 2027-01-31
geotrove share DATASET ben@example.org --editor
geotrove grants DATASET
geotrove unshare DATASET ben@example.org
```

Maps, stories and dashboards:

```sh
geotrove presentations list
geotrove presentations create rain.json
geotrove presentations show ID --draft --json > draft.json
geotrove presentations edit ID draft.json
geotrove presentations publish ID --project PROJECT
geotrove presentations unpublish ID
```

`create` takes the content as JSON, such as `{ "title": "Rain" }`, with `--kind story` or `--kind dashboard` for the other two; [the API](api.md#maps-stories-and-dashboards) says what it may hold. `edit` takes only the file that `show --draft --json` writes, and refuses it if the draft has changed since. `publish` asks you to type the title again. While someone has to review what everyone gets, it sends the draft to them, with `--note` for a note.

A CSV or Parquet file is uploaded like any other. Without places it becomes a table, as does each sheet of an Excel (`.xlsx`) or OpenDocument (`.ods`) file. A table has rows and no map. To ask questions about rows, use [the API](api.md#questions-about-the-data).

`DATASET` and `VERSION` are the ids that `list` and `upload` print. `list`, `show`, `status` and `grants` print JSON with `--json`. `geotrove help upload` explains a command.

The first file of a dataset is shown to others as soon as it is ready, unless an assistant sent it and others can already find the dataset. A later one needs `--note`, and only people who may edit the dataset see it until one of them releases it with `release`.

`share` and `unshare` ask you to type the address again. A script gives it on standard input: `echo ben@example.org | geotrove share DATASET ben@example.org`. To share with a group, use the page of the dataset or the API.

A command ends with 0 when it worked, 1 when it did not, and 2 when it was typed wrongly. Results go to standard output, and progress, questions and errors to standard error.

## After a break

Run the same command again.

- `upload` sends only the parts that have not arrived. If you changed the file, or the server ended the upload, it starts again in the same dataset. An upload that continues keeps its first `--note`. With `--wait`, a file that has arrived is not sent again: the tool only waits.
- `download` writes to a file that ends in `.part` and asks only for the rest.

Short breaks do not need you: the tool tries again by itself. While a command runs, a second one for the same file is refused.
