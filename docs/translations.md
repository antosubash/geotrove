# Translations

The pages and emails are written in English. `app/lang/` holds the other languages. German is the first.

## How it works

- The English text is the key, in Rust, templates and pages alike. A text without a translation reads as written.
- On the server, use `lang::get!` and `lang::choice!`, and `__()` in templates. Laravel's localization guide says how. `invalid!` and `with("status", …)` do not translate by themselves.
- On the pages, use `t`, `tc`, `rich` and `msg` from `resources/js/lib/i18n.tsx`. Keep a sentence in one text, with `:name` for what changes, so that another language can order it.
- Dates and numbers follow `formats()`.
- A person's choice counts, then the institute's setting `default_language`. The API, the command line and the MCP server stay in English.
- An email is in its recipient's language, not in that of whoever caused it: send it with `.locale(language::of_reader(…))`. A test checks that for `mail::to`; the verification email is in the language of the request, whose sender reads it, and the answer to someone who reported a photo without an account in the language they used then.
- Names, titles and other things that people wrote are never translated.

A test fails on a new text that cannot be translated or has no German text: `app/tests/translations.rs` for the server, `app/resources/js/lib/translations.test.ts` for the pages. Both list the files that still wait to be translated. Only take files off those lists. The tests see the usual places, not every string, so look at the page in German too.

After an upgrade of Laravel, `cargo run -p geotrove -- lang:publish de` in `app/` adds its new messages.

## German

Address the reader as "Sie". Prefer words that name no gender ("Person", "wer"). Where there is none, use the plain form, such as "Eigentümer". German runs long, so check each page at phone width.

| English | German |
| --- | --- |
| access log | Zugriffsprotokoll |
| access token | Zugriffstoken |
| account | Konto |
| administrator | Administrator |
| authenticator app | Authentifizierungs-App |
| catalog | Katalog |
| check (photos) | prüfen |
| collection (of photos) | Fotosammlung |
| contributor | Mitwirkende |
| cover (faces, number plates) | verdecken |
| dashboard | Dashboard |
| dataset | Datensatz |
| download | herunterladen, Download |
| draft | Entwurf |
| editor | Bearbeiter |
| email address | E-Mail-Adresse |
| favourite | Favorit |
| file | Datei |
| group | Gruppe |
| layer | Ebene |
| licence | Lizenz |
| log in, sign in | anmelden |
| log out | abmelden |
| make public | veröffentlichen |
| member | Mitglied |
| number plate | Kennzeichen |
| on request | auf Anfrage |
| owner | Eigentümer |
| privacy | Datenschutz |
| project | Projekt |
| recovery code | Wiederherstellungscode |
| release (a version) | freigeben |
| request for access | Anfrage um Zugang |
| review (before publishing) | Begutachtung, begutachten |
| share | teilen |
| staff | Mitarbeitende |
| story | Story |
| style (of a map) | Darstellung |
| two-step sign-in | Zwei-Schritt-Anmeldung |
| upload | hochladen, Upload |
| version | Version |
| withdraw (a version) | zurückziehen |
| withhold (a photo) | zurückhalten |
