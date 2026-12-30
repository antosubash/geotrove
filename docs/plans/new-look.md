# New look plan

**Goal:** Geotrove looks like what it is about. The map fills the screen, and the list or the details lie over it or beside it. Every dataset is recognised by a small picture of its map.

The maintainer chose this look, “Map first”, from three designs on 29 December 2026. The logo and its colours stay as [docs/brand.md](../brand.md) has them. No right, address or step of a task changes, except where a step below says so.

**The designs** show the start page, the catalog and a dataset on a phone, then the catalog and a dataset on a desktop. They set the direction, not every pixel: where a design and a rule in [AGENTS.md](../../AGENTS.md) or [REVIEW.md](../../REVIEW.md#pages) disagree, the rule wins.

![Start page, catalog and dataset on a phone, the dataset also in the dark theme](new-look/phone.webp)

![Catalog and dataset on a desktop](new-look/desktop.webp)

## Order

The steps run one after the other, because each one touches files that the next one builds on. Each is one issue and usually one pull request.

| Step | Issue | Waits for | Suggested model |
| --- | --- | --- | --- |
| 1. A picture of every dataset | [#429](https://github.com/antosubash/geotrove/issues/429) | nothing | Opus |
| 2. Type, colours and the menu | [#430](https://github.com/antosubash/geotrove/issues/430) | nothing | Sonnet |
| 3. Catalog | [#431](https://github.com/antosubash/geotrove/issues/431) | 1, 2 | Sonnet |
| 4. Dataset page | [#432](https://github.com/antosubash/geotrove/issues/432) | 2 | Sonnet |
| 5. Start page | [#433](https://github.com/antosubash/geotrove/issues/433) | 1, 2 | Sonnet |
| 6. All other pages | [#434](https://github.com/antosubash/geotrove/issues/434) | 3, 4 | Sonnet |

## What holds for every page

- **Two layouts.** Pages about a place use the **map layout**: the map fills the window, with a panel of about 420 pixels at its left on a wide screen, and a sheet over its lower part on a phone. All others, such as forms, settings and administration, use the **page layout**: a plain column, as today, with the new menu, type and spacing.
- **The sheet is the page.** On a phone it is ordinary content that scrolls up over a map that stays behind it. It needs no dragging, and nothing in it is reached only by a gesture. One finger on the map moves the map; one finger on the sheet scrolls the page. The sheet always leaves enough of itself in sight to scroll with, so the map never traps anyone.
- **Tab order follows the page:** menu, panel or sheet, then the map and its buttons.
- **Buttons on a map** have a ground of their own, so they can be read on any data. They are at least 44 by 44 pixels.
- **Both themes, both languages.** German texts are longer: no row of buttons or filters may rely on the English width.
- **One source for the look.** It comes from the variables in `app/resources/css/app.css` and from the components in `app/resources/js/components/ui`, not from copies of them.
- **An institute's name and logo** keep their place below those of Geotrove, also where the menu is narrow.

## Step 1: A picture of every dataset

`GET /versions/{version}/picture` answers with a PNG of the whole map of a version, in the style its owner saved, on the ground of the default basemap. It is square, 256 by 256 pixels, as large as a tile, which is enough for the rows of a list on a phone.

- **Access is the one of tiles.** The route loads the version with `served_to`, before anything else, and gets a line in the access matrix. Someone who may only find a dataset gets 404 and sees a sign for its type instead, because its place is not shown to them either. Lists give the address of a picture only to those who may open it.
- **It is not an opening.** A list shows many pictures at once. Writing each into the access log, or counting it, would make both useless. Opening the page or drawing its map is still logged.
- **Rasters** use `geotrove_tiles::preview`, which exists. NetCDF files show their first map.
- **Vectors** are drawn on the server from the tiles of the lowest zoom levels that hold them, with a library that draws shapes. Sending those tiles to the browser for each card would be too much for a phone. A picture draws at most a fixed number of tiles and shapes, and shows what it has by then.
- **Collections** need a way of their own, because `served_to` never gives out their archive. The same address shows the first photo that this visitor may open and that nothing hides from others, in its covered copy. No such photo, no picture.
- **Drawing** takes a permit from the same limit as tiles. The browser keeps a picture privately and asks again each time, so taking access away works at once. A drawn picture is kept in the memory of the app, by version and style. Storing it on disk comes only if measuring shows that this is too slow.

**Tests:** the access matrix; a raster picture against GDAL's colours at some places; a picture of polygons, lines and points; a changed style gives another picture; no entry in the access log; a withdrawn version.

## Step 2: Type, colours and the menu

- **Type:** [Red Hat Text](https://github.com/RedHatOfficial/RedHatFont) replaces the reader's own font for everything but titles. It belongs to Red Hat Display, has the same open licence and is served by the app. `docs/brand.md` changes with it. Emails keep the font of the reader.
- **Menu on a wide screen:** a narrow bar in Ink with a sign and a word for each page. The current page stands on Gold, with its words in Night. What waits for someone keeps its number. German words must fit; a long one gets a shorter word, not smaller type.
- **Menu on a phone:** the bar at the top stays on pages with the page layout. On the map layout the menu button floats over the map.
- **Corners and lines:** 12 pixels for controls, 16 for cards, 24 for the sheet. Cards in a list lose their frame once they get pictures, in the steps below.

## Step 3: Catalog

- The map is always there. It fills what the panel leaves, and the button “Show map” goes away. On a phone the list lies in the sheet.
- Each filter is a button that opens its own field. The filter that is set says so on its button. The search with a plain question is one more of these buttons: its field says which provider gets the question, and there is no room for that above a map.
- Each dataset is a row with its picture, title, type, years and owner. Its description moves to the card that opens on the map.
- Choosing an outline marks its row and opens that card, as pointing at a row marks its outline today.
- Pages of results, sorting, the search within a map area and everything in the address stay as they are.

## Step 4: Dataset page

- The map fills the window. The panel or sheet holds, in this order: what needs attention, title, owner and facts, “Download” and “Use in a map”, the legend, the description, and then one line for each further part: details and citation, other programs, other websites, and what only the owner sees.
- On a wide screen the legend lies on the map.
- Each of those lines opens in place, as the folds on phones do today.
- The fields that change the colours of a raster open below its legend. Its author changes the saved style on the style page, as today.
- A dataset without a map, such as one that is still converted or has failed, uses the page layout.

## Step 5: Start page

- A picture of the terrain around Krems, made from the test data and served by the app, stands behind the search and the newest public datasets with their pictures. It is decoration, and says nothing about what the institute has.
- The search field leads to the catalog. The name and logo of the institute and the buttons to log in and register stay.

## Step 6: All other pages

Maps get the map layout, and stories and dashboards the new type and spacing. Lists of datasets, projects and presentations get rows with pictures. Forms, account and administration follow from step 2 and are only checked. The designs of these pages are drawn first and shown to the maintainer. The lists of datasets come first, because nothing else changes them. The list of a person's datasets also says which ones are public.

## Sources of the pictures

The designs use the [test data](../../tests/data/README.md): © ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium. Contains modified Copernicus Sentinel data 2023. Produced using Copernicus WorldDEM-90 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved. Sea temperature and weather stations: NOAA. Borders: Natural Earth. Photo: “Minor flooding near Cullen Park after Hurricane Ike” by karllehenbauer, [CC BY 2.0](https://creativecommons.org/licenses/by/2.0/). The names of people are made up.
