# User guide

How to add data to Geotrove, decide who sees it, and get data out of it.

## Accounts

Choose English or German in the menu, or below the sign-in form. An account remembers the choice. Parts that are not translated yet show in English.

Log in with your email address and password, or with your institute account if the login page offers it. If you have no account and cannot create one, ask the owner of a dataset to send you an invitation to it.

If you log in with a password, **Account**, in the menu under your name or initials, changes your name, email address and password. There you can also turn on two-step sign-in, which then asks for a code from an app on your phone too. Save the recovery codes that it shows. Each logs you in once if you lose the phone. With an institute account, the institute looks after these.

## Upload data

1. Open **Datasets** and choose **New dataset**.
2. Give it a title and a licence. The licence says what others may do with the data.
3. On the dataset's page, choose the file and **Upload**. It takes GeoTIFF, NetCDF, GeoPackage, zipped Shapefile, GeoParquet, GeoJSON and CSV. A zip may also hold one GeoTIFF, NetCDF, GeoPackage or GeoJSON file instead, together with the files that belong to it. A zip that holds a shapefile is read as that shapefile. A CSV file, or a Parquet file without shapes, needs columns of degrees named `longitude`, `lon`, `long`, `lng`, `centroid_x` or `x`, and `latitude`, `lat`, `centroid_y` or `y`. The dataset page says which two placed the points. If the columns are named otherwise, or hold no degrees, the dataset page shows the file's columns, and you choose the two there. The page says how large a file may be.
4. Keep the page open until the upload is done. If it stops, choose the same file again, in the same browser, to continue.

The map appears once the file has been converted. A new dataset is yours alone until you share it.

**Let AI draft the texts.** If your institute has set an AI provider, the page where you edit the details offers **Draft with AI**. It says who gets what: the present title, description and keywords, and names such as those of columns, but no rows, values, file names or people. A provider outside the institute gets this only if everyone can open the dataset, or its owner has switched on **AI assistants may read this**. Accept or reject each draft, and check what it says. Nothing is stored until you save.

**Ask the catalog.** With an AI provider set, the **Catalog** also has a button **Ask**. It takes a question, such as “rasters about rain in Austria since 2015”. A model turns it into words, a map area, dates, the type, a keyword, a licence and an order, and the catalog opens with these set, where you can change or remove each. It finds nothing that the same filters would not. The provider gets your question, the types of data and the date of today, and nothing from the catalog, so do not put into a question what it should not learn. You need an account for this, and it counts towards the same limit for a day as the drafts.

Of a NetCDF file, choose the variable in the list below the map, and the time with the slider, **Step back**, **Step on** or **Play**. A tap shows the value at that time. The address of the page then names the map, so a link shows the same one. In **Edit map style**, each variable has its own style.

A record on Zenodo can be copied instead: choose **Import it from there** on the New dataset page. A record that lists the files of a shapefile one by one offers them as one map, with `.shx` and `.dbf` beside the `.shp`; they are kept as one zip.

Photos are uploaded as a zip archive of JPEG files. They appear on a map where they were taken; those that do not say where can be placed on it by hand. A program covers the faces and number plates that it finds. It can miss some, so check every photo: open the collection and press “Check the photos”. Say that a photo looks fine, withhold it, or press “Cover more” and draw over what the program has missed. The photo then has to be checked again. “Delete” removes a photo with its original for good. The other originals are deleted 30 days after the check, unless you turn on “Keep the originals” on the page of the collection. You get an email a week before; without it, nothing is deleted.

Everyone who sees a photo can report it with “Report”, also without an account. A report about something private or offensive hides the photo from others at once. The owner and the editors find such reports under “Reports” in the menu, and decide there: show the photo, withhold it, or say that it is corrected. The owner can also delete it. They do not see who sent the report. An email tells them at once when a photo is hidden, and at most once a day about other reports. Administrators can decide too if nobody else does: they look at the reported photo, which the access log shows, and keep or withhold it. Whoever sent it finds what became of it on their account page, under “Photos you have reported”. People without an account can leave an email address and get one email instead. The form also shows whom to ask, if an administrator has set the help contact.

Share the collection as in [Share](#share). Others see a photo only once it is checked, and never its original or the name of its file. An editor can check, cover, withhold and place photos too, and add more; what an editor has checked opens to everyone who sees the collection. Everyone else sees the photos of a public collection only if the licence lets others use them, so not with “All rights reserved”. These photos can also be shown on other maps, see [below](#show-public-photos-on-another-map). Only you can change the licence, delete photos and download originals.

### Show public photos on another map

All photos that everyone may see, and that have a place, are in one list at `/public/images.geojson` below the address of your Geotrove. The page of a public project shows the address of a list with only its photos. No account is needed.

- **QGIS:** choose **Layer**, **Add Layer**, **Add Vector Layer**, then **Protocol: HTTP(S)**, and paste the address.
- **A website:** Leaflet, MapLibre and OpenLayers read GeoJSON from an address.

Each point has the addresses of the photo in three sizes, `small`, `medium` and `full`, its `licence`, whom to name (`credit`, with at most three authors), its collection and the `page` of that collection. Read the list again instead of keeping copies: a photo that is withheld, or hidden by a report, is missing from it at once. It holds at most the newest 5,000 photos; `numberMatched` says how many there are.

### Correct a file

On the dataset's page, upload the corrected file and say what has changed. It becomes a new version, which others see only once it is checked and released with **Release**.

**Earlier versions stay open.** Whoever can see the dataset can also download every version that was released before. If an old file holds something that nobody should get, withdraw that version, see [Remove](#remove).

## Share

On the dataset's page:

- **Share with people** gives someone access by email address. A viewer sees and downloads. An editor also changes details and map style, and uploads and releases files: what an editor releases reaches everyone who sees the dataset, also the public. Only you, the owner, can share it. You can set a last day of access.
- **Project and access**, then **Change**, puts the dataset in a project or opens it to all staff of the institute. A project alone shows it to nobody: choose under **Who may see it** how far it may go.

**Let people find data that they have to ask for.** Under **Project and access**, then **Change**, switch on **Everyone may find it and ask for access**. The dataset is then in the catalog for everyone, with its title, description and other details, your name, and the number, date and size of each released version. Nobody gets the map, the place, the file or its name that way. The page lists what everyone learns before you save. Read your own description again: it must not give away what has to stay secret. You can add terms there, which everyone can read and whoever asks has to accept. People then ask on the page of the dataset and say why. Whoever has no account also gives a name and an email address, which nobody has checked; if you agree, they get an invitation there. An answer you write goes along. You get an email, and the menu shows under **Requests** how many wait. There you grant each one, if you like until a day, or refuse it, with an answer if you want to give one. Who gets access is then listed under sharing, like everyone else.

**If your institute reviews what goes to everyone**, the page says **Send for review** instead of **Save** once you make a dataset public, set a day for that, or let everyone find it. It names the group that reviews. From then on, the people in it see the dataset, with your name and the note that you can add. Once one of them approves, what you chose happens at once. If they refuse, you read why on the same page. Until then you can choose **Take it back**. A new version of such a dataset is sent in the same way, on its own page. Sharing with people, a project or staff needs no review.

**If you review for your institute**, the menu shows **To review** while something waits. Open each dataset, look at the map, the files and the details, and then approve or refuse. An approval counts for what the page showed: if the dataset has changed since, you have to look again. You no longer see the dataset once somebody has decided, unless you have access in another way.

**Maps, stories and dashboards are reviewed too.** If you publish one in a public project, the page says **Send for review**. The group reads your draft, with your name and your note, as people without an account would get it. Until one of them approves, readers keep what you published before. If you change the draft, the review ends, and you send it again when it is ready. An approval publishes exactly what the reviewer saw: if a dataset in it becomes public later, only the members of the project and staff see what you made from it, until you publish again. In a project that is not public, nobody has to look. If such a project becomes public, its page tells you that not everyone sees it yet.

**Projects** groups datasets for people who work together. Its owner adds members. Each dataset stays with its owner, who decides what the project may show.

The page of a project shows what it is about, then the maps, stories and dashboards published in it, then its datasets. The owner writes that text and chooses what comes first under **Settings and members**, where the members and the access are too. A shared link to a public project shows its name and the start of the text.

The **Access log**, under sharing, shows who opened or downloaded your dataset. People without an account are only counted. If an administrator has to look at a private dataset, they open it for one hour with a reason. You get an email with the reason, and it is listed there too.

The page of your dataset also says how often it was opened and downloaded, counted each night. **See each month** shows this by month and by way in: browser, scripts and AI assistants. Your own use and search engines are not counted. Everyone sees the totals of a public dataset.

## Publish

Under **Project and access**, choose **Everyone**, or set a day on which the dataset becomes public. The page lists what everyone will see, every released version included. Read it: each download is the file as it was uploaded, with everything in it. Then tick that you have checked the list, and **Save**.

If the dataset is in a project, what you choose is the most that you agree to. It becomes public only once the owner of the project opens the project to everyone, which they can do without asking you again. Staff access works the same way. To keep that decision yourself, leave the dataset out of projects.

Public means that people without an account can find and download the data. You can close it again, but copies that people have downloaded stay with them.

## Dashboards

A dashboard shows numbers, charts, texts and a map on one page. Under **Maps**, choose **Dashboard** and create the draft. **Add a number or chart** takes a dataset with rows, such as a GeoPackage, and then asks what to show and how: one number, bars or a line. **Add a text** and **Add a map** put those beside them. Give each tile a heading and half or the full width, and order them with the arrows. On a phone they stand below each other, except two numbers of half the width, which share a row. The draft is saved as you go.

**Only some rows** narrows one chart, for example to one country or to what was measured after a date. Add a condition: a column, what it has to be, and a value. A row is counted if it fits all conditions. Readers see under the chart which rows it counts. Charts in stories can do the same.

**Choice for readers** lets a reader narrow the whole dashboard, for example to one country. Pick a column, tick up to 20 of its values, and check for each other dataset which column holds the same values. Choosing one narrows the charts and the map together, and the address of the page keeps it. A chart of data without such a column says that the choice does not count for it. Only readers who may open the dataset that the values come from get the list.

**Publish** shows it to whoever sees the project that you choose. A reader gets only the tiles about data that they may open anyway, and the others move up. The page can be printed.

## Find and download

**Catalog** lists everything you may see, and what you can find but have to ask for, marked **On request**. A search by area leaves those out, because their place is not shown. Search for words, or narrow by type, licence, keyword, time or an area on the map.

To get data marked **On request**, log in, open its page and write to its owner what you need it for. You get an email with the answer. **Requests for access**, on your account page, lists what you have asked for. After a refusal you can ask again 30 days later.

On a dataset's page, **Download** gives you the file as it was uploaded. **How to cite**, with the details and versions, has the text to copy into your own work.

## Remove

Owners can withdraw a released version, one version at a time, from that version's own page. Others then no longer get its file; editors still do. The title and description stay visible, and so does a reason if you give one.

Owners can also delete the whole dataset. That cannot be undone.

## Tell a story

Choose **Maps**, create a story and add its datasets. Then add sections. Each section has a text and can hold one chart from the rows of a dataset and one photo. The photo is one of a collection that you may open, and shows its licence and credit; describe what is in it for those who cannot see it. Readers get only the photos that they could open in the collection, and a photo that is withheld, reported, deleted or waiting for a new check is gone from the story at once. Before publishing, you see which photos some readers will miss. Move the map in the section to the place that it should show, choose **Use this view**, and switch the layers that readers see there. Publish the story in a project when it is ready. Readers scroll through the text, and the map follows. A link copied while reading opens the story at that section.

## Show a map on another website

Anyone who may see a public dataset can put its map into a web page. Open the dataset page, choose a height under **Show on another website**, copy the lines of HTML and paste them into the page. The frame shows the map with its legend, the time slider of a NetCDF file, the title and a link to the dataset. It sets no cookie, and visitors see what a guest sees, also when they are signed in.

A NetCDF file with a time slider needs the height 600 to show everything without scrolling.

The language is the institute's. Add `?lang=en` or `?lang=de` to the address to choose one. When the dataset stops being public, the frame stops showing the map.

## Show a map, a story or a dashboard on another website

A published map, story or dashboard that everyone may see can also be put into a web page. Open its page, choose a height under **Show on another website**, copy the lines of HTML and paste them into the page. Visitors see what a guest sees, also when they are signed in, so a dataset that only some people may open is left out.

A story scrolls inside its frame, with buttons at the bottom that lead through its sections. Give it a height of at least 600 pixels, so that its map stays in view. `?lang=` chooses the language, as for the map of a dataset.

## QGIS and other programs

A dataset's page has a part **Use in QGIS and other programs**. It shows the address and the steps in QGIS. The address gives the newest released version:

| The file | In QGIS, **Layer**, **Add Layer**, then | What you get |
| --- | --- | --- |
| Raster | **Add WMS/WMTS Layer** | The map, with the colours of the dataset page |
| Vector | **Add WFS / OGC API - Features Layer** | The shapes with their attributes |

A vector file that was uploaded some time ago may give an address of map tiles instead, with **Add Vector Tile Layer**. Such an address names one version, so change it after a new release, and tiles simplify the shapes. Upload the file again to get its shapes whole, with every row that has one.

Public datasets need no token. For the others, create one under **Access tokens**, in the menu under your name or initials, and choose **A script**. In QGIS, add it to the connection under **Authentication**: a configuration of the type **API Header**, with the key `Authorization` and the value `Bearer` followed by a space and the token. A token is like a password: keep it to yourself.

### Python and R

The address of a vector file also works in Python and R. For data that is not public, first put this line into a file `geotrove-header.txt`, with your token in it:

```text
Authorization: Bearer geotrove_…
```

```python
import os
import geopandas  # with pyogrio

os.environ["GDAL_HTTP_HEADER_FILE"] = "geotrove-header.txt"
shapes = geopandas.read_file("OAPIF:https://geotrove.example.org/api/datasets/…/features")
del os.environ["GDAL_HTTP_HEADER_FILE"]
```

```r
library(sf)

Sys.setenv(GDAL_HTTP_HEADER_FILE = "geotrove-header.txt")
shapes <- st_read("OAPIF:https://geotrove.example.org/api/datasets/…/features")
Sys.unsetenv("GDAL_HTTP_HEADER_FILE")
```

While that variable is set, GDAL sends your token with every request it makes, also to other servers. So the last line takes it away again. A public dataset needs neither the file nor the lines that name it. A file with several layers has one for each: name it with `layer="2"`. To find datasets by place and time, use [STAC](api.md#find-datasets-with-stac); for the original files, [the API](api.md).

## AI assistants and scripts

Scripts and AI assistants use an access token, which you create under **Access tokens**, in the menu under your name or initials.

**For an AI assistant, choose An AI assistant.** It then reads only public datasets and those whose owner switched on **AI assistants may read this**, and changes to what others can see are refused or wait for you to confirm them. A token for **A script** sees what you can, and changes it if you let it: never give one to an assistant. What an assistant reads goes to the company that runs it. See [the API](api.md) and [the command line tool](cli.md).
