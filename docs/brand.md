# Brand

How to use the Geotrove logo, colours and type.

The mark is a G on a grid of four by four map cells. The gold cell inside is the find: the piece of data that a trove is kept for.

## Logo

| File | Use it |
| --- | --- |
| [logo-light.svg](brand/logo-light.svg) | on white and other light grounds |
| [logo-dark.svg](brand/logo-dark.svg) | on dark grounds |
| [logo-one-colour.svg](brand/logo-one-colour.svg) | where only one colour can be printed |
| [mark-light.svg](brand/mark-light.svg), [mark-dark.svg](brand/mark-dark.svg), [mark-one-colour.svg](brand/mark-one-colour.svg) | where the name already stands nearby, or there is no room for it |

- Leave at least one cell, a quarter of the height of the mark, free on every side.
- Show the mark at 16, 32, 48 or another multiple of 4 pixels, so that its edges stay sharp. Do not go below 16, except in `favicon.ico`, whose smallest icon needs a margin around it.
- Do not round, tilt, outline or recolour it, and do not move the gold cell.
- Write the name “Geotrove” in text, with one capital letter.

The icons in `app/public` are for browser tabs and phones. `favicon.svg` changes with the light or dark setting of the browser. The others show the mark on Night, because they cannot change: `favicon.ico`, `apple-touch-icon.png`, and `mail-mark.png` for emails, where many programs show no SVG. The programs of AI assistants get `favicon.svg` and `apple-touch-icon.png` for their list of connections.

`link-preview.png` is what a chat or a social network shows for a link to Geotrove. It is 1280 by 640 pixels, the size that GitHub asks for. When it changes, also upload it in the settings of the repository, under General, Social preview.

## Beside the logo of an institute

An institute that runs Geotrove can add its own name and logo on the administrators' settings page, as `institute_name` and `institute_logo`. They stand below the logo of Geotrove, never in place of it: in the menu, on the start, sign-in and error pages, and in emails. In dark mode the logo gets a white ground, so choose one that is easy to see on white.

In code, use the component `Institute`. An email shows them if `institute_brand::show_in_emails` runs before it is written.

## Colours

| Name | Value | Use it for |
| --- | --- | --- |
| Ink | `#1B2A41` | the mark and the name on light grounds; main buttons and links in light mode |
| Gold | `#F2B632` | the one cell of the mark; main buttons and links in dark mode |
| Night | `#111A2A` | the ground of icons; text on Gold |
| Paper | `#F4F6FA` | the mark and the name on dark grounds |

- Never write in Gold on a light ground: it is too pale to read there. Text on Gold is Night.
- The colours are for the app around a map, never for data on it. A map takes its colours from its style.
- Greys come from the slate scale of Tailwind, which has a little of the blue of Ink. `app/resources/css/app.css` puts them in place of zinc, so code and Flux components keep writing `zinc`.
- In code, use `accent` for what follows light and dark mode, and `ink`, `gold`, `night` and `paper` only for the mark itself and for the menu, which has the ground of Ink in both modes, with the current page on Gold.

## Type

- **Name and page titles:** [Red Hat Display](https://github.com/RedHatOfficial/RedHatFont), bold. The app serves it itself, so no visitor asks another server for it. Its licence is the SIL Open Font License 1.1.
- **Everything else in the app:** Red Hat Text, which belongs to it and has the same licence. The app serves it too.
- **Emails:** the font of the reader's own system.

The name in the logo files is drawn as shapes, so they need no font. In the app the name is text, because `APP_NAME` can change it. The mark stays the same.
