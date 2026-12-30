# Upload and describe data

[All tasks](../guide.md)

## Upload

1. Open **Datasets** and choose **New dataset**.
2. Give it a title and a licence. The licence says what others may do with the data.
3. On the dataset's page, choose the file and **Upload**. It takes GeoTIFF, NetCDF, GeoPackage, zipped Shapefile, GeoParquet, GeoJSON and CSV. A zip may also hold one GeoTIFF, NetCDF, GeoPackage or GeoJSON file instead, together with the files that belong to it. A zip that holds a shapefile is read as that shapefile. A CSV file, or a Parquet file without shapes, needs columns of degrees named `longitude`, `lon`, `long`, `lng`, `centroid_x` or `x`, and `latitude`, `lat`, `centroid_y` or `y`. The dataset page says which two placed the points. If the columns are named otherwise, or hold no degrees, the dataset page shows the file's columns, and you choose the two there. The page says how large a file may be.
4. Keep the page open until the upload is done. If it stops, choose the same file again, in the same browser, to continue.

The map appears once the file has been converted. A new dataset is yours alone until you share it.

A record on Zenodo can be copied instead: choose **Import it from there** on the New dataset page. A record that lists the files of a shapefile one by one offers them as one map, with `.shx` and `.dbf` beside the `.shp`; they are kept as one zip.

For photos, see [Photo collections](photos.md).

## Describe it

**Edit details** changes the title, description, keywords, authors, the time that the data covers and where it comes from. Good details help others find the data.

**Let AI draft the texts.** If your institute has set an AI provider, the page where you edit the details offers **Draft with AI**. It says who gets what: the present title, description and keywords, and names such as those of columns, but no rows, values, file names or people. A provider outside the institute gets this only if everyone can open the dataset, or its owner has switched on **AI assistants may read this**. Accept or reject each draft, and check what it says. Nothing is stored until you save.

## Set how the map looks

**Edit map style** sets the colours, classes, labels and what a tap on a shape shows. A raster can be coloured by a range of values or in classes, and one value, such as a background, can be left out. **Save as default view** shows your style to everyone who may open the dataset. **Remove saved style** goes back.

## Correct a file

On the dataset's page, upload the corrected file and say what has changed. It becomes a new version, which others see only once it is checked and released with **Release**.

**Earlier versions stay open.** Whoever can see the dataset can also download every version that was released before. If an old file holds something that nobody should get, withdraw that version, see [Withdraw or delete](#withdraw-or-delete).

## Withdraw or delete

Owners can withdraw a released version, one version at a time, from that version's own page. Others then no longer get its file; editors still do. The title and description stay visible, and so does a reason if you give one.

Owners can also delete the whole dataset. That cannot be undone.
