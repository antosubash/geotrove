# Photo collections

[All tasks](../guide.md)

To start a collection, open **Datasets**, choose **New dataset** and then **Photos**, and confirm that you may upload them. Photos are uploaded as a zip archive of JPEG files. They appear on a map where they were taken; those that do not say where can be placed on it by hand. A program covers the faces and number plates that it finds. It can miss some, so check every photo: open the collection and press “Check the photos”. Say that a photo looks fine, withhold it, or press “Cover more” and draw over what the program has missed. The photo then has to be checked again. “Delete” removes a photo with its original for good. The other originals are deleted 30 days after the check, unless you turn on “Keep the originals” on the page of the collection. You get an email a week before; without it, nothing is deleted.

![A collection with its photos on the map](images/photos.jpg)

![Checking a photo](images/check-photos.jpg)

## Reports about photos

Everyone who sees a photo can report it with “Report”, also without an account. A report about something private or offensive hides the photo from others at once. The owner and the editors find such reports under “Reports” in the menu, and decide there: show the photo, withhold it, or say that it is corrected. The owner can also delete it. They do not see who sent the report. An email tells them at once when a photo is hidden, and at most once a day about other reports. Administrators can decide too if nobody else does: they look at the reported photo, which the access log shows, and keep or withhold it. Whoever sent it finds what became of it on their account page, under “Photos you have reported”. People without an account can leave an email address and get one email instead. The form also shows whom to ask, if an administrator has set the help contact.

## Share a collection

Share the collection as in [Share and publish](share.md). Others see a photo only once it is checked, and never its original or the name of its file. An editor can check, cover, withhold and place photos too, and add more; what an editor has checked opens to everyone who sees the collection. Everyone else sees the photos of a public collection only if the licence lets others use them, so not with “All rights reserved”. These photos can also be shown on other maps, see [below](#show-public-photos-on-another-map). Only you can change the licence, delete photos and download originals.

## Show public photos on another map

All photos that everyone may see, and that have a place, are in one list at `/public/images.geojson` below the address of your Geotrove. The page of a public project shows the address of a list with only its photos. No account is needed.

- **QGIS:** choose **Layer**, **Add Layer**, **Add Vector Layer**, then **Protocol: HTTP(S)**, and paste the address.
- **A website:** Leaflet, MapLibre and OpenLayers read GeoJSON from an address.

Each point has the addresses of the photo in three sizes, `small`, `medium` and `full`, its `licence`, whom to name (`credit`, with at most three authors), its collection and the `page` of that collection. Read the list again instead of keeping copies: a photo that is withheld, or hidden by a report, is missing from it at once. It holds at most the newest 5,000 photos; `numberMatched` says how many there are.
