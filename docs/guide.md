# User guide

How to add data to Geotrove, decide who sees it, and get data out of it.

## Accounts

Log in with your email address and password, or with your institute account if the login page offers it. If you have no account and cannot create one, ask someone to share a dataset with your email address: you then get an invitation.

Under your initials, **Account** changes your name, email address and password. There you can also turn on two-step sign-in, which asks for a code from an app on your phone as well. Save the recovery codes that it shows. Each logs you in once if you lose the phone.

## Upload data

1. Open **Datasets** and choose **New dataset**.
2. Give it a title and a licence. The licence says what others may do with the data.
3. On the dataset's page, choose the file and **Upload**. It takes GeoTIFF, GeoPackage, zipped Shapefile, GeoParquet, GeoJSON and CSV. The page says how large a file may be.
4. Keep the page open until the upload is done. If it stops, choose the same file again to continue.

The map appears once the file has been converted. A new dataset is yours alone until you share it.

A record on Zenodo can be copied instead: choose **Import it from there** on the New dataset page.

Photos are uploaded as a zip archive of JPEG files. They appear on a map where they were taken. Photos cannot be shared yet.

### Correct a file

Use **Upload a corrected file** and say what has changed. It becomes a new version, which others see only once you check it and choose **Release**. Earlier versions stay, each with its own address for citing it.

## Share

On the dataset's page:

- **Share with people** gives someone access by email address. A viewer sees and downloads. An editor also changes details and map style, and uploads and releases files. You can set a last day of access.
- **Project and access**, then **Change**, puts the dataset in a project or opens it to all staff of the institute.

**Projects** groups datasets for people who work together. Its owner adds members. Each dataset stays with its owner, who decides what the project may show.

The **Access log** shows who opened or downloaded your dataset.

## Publish

Under **Project and access**, choose **Everyone**, or set a day on which the dataset becomes public. The page first lists what everyone will see. Read it: the download is the file as you uploaded it, with everything in it.

Public means that people without an account can find and download the data. You can close it again, but copies that people have downloaded stay with them.

## Find and download

**Catalog** lists everything you may see. Search for words, or narrow by type, licence, keyword, time or an area on the map.

On a dataset's page, **Download** gives you the file as it was uploaded. **How to cite** has the text to copy into your own work.

## Remove

Owners can withdraw a released version, with a reason that others read, or delete the whole dataset. Deleting cannot be undone.

## Programs and AI assistants

Scripts and AI assistants use an access token, which you create under **Access tokens**. What an assistant reads goes to the company that runs it. See [the API](api.md) and [the command line tool](cli.md).
