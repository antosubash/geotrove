# QGIS, scripts and AI assistants

[All tasks](../guide.md)

## QGIS and other programs

A dataset's page has a part **Use in QGIS and other programs**. It shows the address and the steps in QGIS. The address gives the newest released version:

| The file | In QGIS, **Layer**, **Add Layer**, then | What you get |
| --- | --- | --- |
| Raster | **Add WMS/WMTS Layer** | The map, with the colours of the dataset page |
| Vector | **Add WFS / OGC API - Features Layer** | The shapes with their attributes |

A vector file that was uploaded some time ago may give an address of map tiles instead, with **Add Vector Tile Layer**. Such an address names one version, so change it after a new release, and tiles simplify the shapes. Upload the file again to get its shapes whole, with every row that has one.

Public datasets need no token. For the others, create one under **Access tokens**, in the menu under your name or initials, and choose **A script**. In QGIS, add it to the connection under **Authentication**: a configuration of the type **API Header**, with the key `Authorization` and the value `Bearer` followed by a space and the token. A token is like a password: keep it to yourself.

## Python and R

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

While that variable is set, GDAL sends your token with every request it makes, also to other servers. So the last line takes it away again. A public dataset needs neither the file nor the lines that name it. A file with several layers has one for each: name it with `layer="2"`. To find datasets by place and time, use [STAC](../api.md#find-datasets-with-stac); for the original files, [the API](../api.md).

## Access tokens for scripts and AI assistants

Scripts and AI assistants use an access token, which you create under **Access tokens**, in the menu under your name or initials.

**For an AI assistant, choose An AI assistant.** It then reads only public datasets and those whose owner switched on **AI assistants may read this**, and changes to what others can see are refused or wait for you to confirm them. A token for **A script** sees what you can, and changes it if you let it: never give one to an assistant. What an assistant reads goes to the company that runs it. See [the API](../api.md) and [the command line tool](../cli.md).

![Creating an access token](images/tokens.jpg)

On the page of one of your datasets, **AI assistants** lets assistants read it. When an assistant that works through MCP proposes to share, publish or delete a dataset, the proposal waits under **To confirm** in the menu until you agree. It cannot publish or delete maps, stories and dashboards.
