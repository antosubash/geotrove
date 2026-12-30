# Table datasets

A CSV or Parquet file without places becomes a **table**: a dataset with columns and rows, and no map. Today it is refused. Issues #458 to #461.

## Decisions

- `table` is a kind of version, beside `raster`, `vector` and `images`. The dataset stays an ordinary one, so access, sharing, review and storage limits do not change.
- Nothing treats a table as a map. It has no footprint, tiles, style or picture, and map services answer as for any version without a map. STAC lists it with `geometry: null`.
- The original is never changed.
- Uploading asks nothing extra. With coordinates found by name, a file becomes points as before. Without them, or if no row holds degrees, it becomes a table.
- Choosing the coordinate columns of a ready table makes the next version from the same original, because a ready version never changes. Columns that were chosen can be chosen again in the same way.
- A guess is shown and can be changed: separator, text encoding, column types.

## Facts of a table

`{"layers":[{"name":"population","source":{"rows":3,"columns":[{"name":"code","type":"String"}]}}],"tables":1}`

The rows are in `derived/{version}/table-0.parquet`. `layers` is a list, so that one upload can hold several tables later.

## Spreadsheets

Excel (`.xlsx`) and OpenDocument (`.ods`) files are read by the converter with `calamine`, never by GDAL.

- Each sheet with a value is one table, under the name of the sheet. Hidden sheets are left out. The original holds them all the same.
- The first row with a value names the columns. A title or notes above the names are passed over only where they look like that: within the first 20 rows, rows of one cell each, then at least three words, then a row of several values. Otherwise the title names a column, and no row is lost. A single named column above rows of three words would be taken for a title.
- A formula without a stored value, and a cell that shows an error, are empty. Fractions of a second are kept.
- An `.ods` file is read whole, so a very large one is refused for memory, and one with a sheet that reaches row 1,048,576 for its rows. `.xlsx` is read row by row. The `.ods` reader drops columns past 16,384, which no spreadsheet program writes.
- Reading is stopped after 20 minutes.
- A cell with more than 32,767 characters is refused, and a file that stands for more than 100 million cells or 256 MB of text, or a hundred times its own size if that is more.
- The types come from the cells, so a code that is typed as text stays one. A column that mixes types is text.
- The app takes both endings. The version becomes a `table` when the converter says so, and offers no columns to choose.
- A spreadsheet makes no map, also if it has columns of longitude and latitude.
- At most 100 sheets and 1999 columns. The converter job sends `"format": "xlsx"` or `"ods"` with `"kind": "vector"`, and gets `"kind": "table"` with one layer for each sheet.

## Order of the pull requests

Each leaves `main` ready to release.

1. **The app knows tables** (#458). The kind, its facts and every place that lists or serves a version. Nobody can make a table yet, and the pages do not know it.
2. **The converter writes tables**, only when `job.json` has `"or_table": true`, which the app does not send yet. Its answer then has `"kind": "table"` beside the facts, and `columns`, the list that a refusal gives today. Parquet without shapes keeps its types. Columns that were chosen and hold no degrees are still refused, and so is Parquet with a broken `geo` entry.
3. **Points from a ready table:** choosing columns makes the next version. Like a corrected file, it waits to be released.
4. **The switch:** the app sends `or_table`. The dataset page and the lists, which would break on a table without their changes (kind labels, icons, facts without a shape type), the catalog filter, the types that a catalog question sends to the AI provider, texts, the guide and the privacy page where needed.
5. Later, one subject each: separators including `|`, Windows-1252, a choice of both for the owner, keeping files that cannot be read, dates.

Then #459 (charts, also from a column for each year), #460 (API, command line, MCP) and #461 (spreadsheets and several tables).
