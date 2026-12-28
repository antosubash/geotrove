# Sample photos

28 photos for image collections, and for trying out the blurring of faces and number plates. The tests of the converter use those in this folder.

- **In this folder:** 8 photos without people or number plates, and a drawing.
- **In `private/`:** 20 photos, most with real people or number plates. Git ignores this folder, because the repository is public. Run `./fetch.sh` to download them.

Use `private/` only for trials by hand on your own machine. Never commit or publish anything from it, blurred or not, and never use it in an automated test, in CI or in a demo.

| Good for testing | Photos |
| --- | --- |
| Faces: groups, side-on, blurred, half hidden, under caps | `meeting`, `large-group`, `surgical-caps`, `runners` |
| Photos stored on their side | `sideways-portrait`, `sideways-beach` |
| Faces behind a windscreen | `safety-car`, `jeep` |
| Number plates from several countries | `old-car`, `parked-car`, `city-traffic`, `car-show`, `safety-car` |
| Small or dark plates | `dark-garage`, `road-bridge`, `bus` |
| Street scenes | `downtown`, `one-way-street`, `highway`, `scooter`, `flooded-road` |
| Faces that are not people, and must stay sharp | `statue-face`, `garden-gnomes`, `painted-portrait` |
| Signs and numbers that are not plates | `speed-sign`, `numbered-doors`, `level-crossing` |
| A person without a face, a car with a plate and one without | `drawn-street` |
| Nothing to hide | `colosseum`, `brick-wall` |

`sources.csv` lists every photo with its title, author, page, licence and checksum.

## Faces and plates marked by people

`boxes.csv` holds the faces and plates that Open Images marked by hand. Positions run from 0 to 1, from the top left corner. `is_depiction` is 1 for a statue, toy or painting.

The marks are not complete. `runners`, for example, has clear faces without a mark, and `scooter` a plate. In `jeep`, the marked plate is an empty holder. So use them to find what a detector missed, but look at a photo before you count an extra find as a mistake.

## What is missing

- **Positions:** none of the photos has GPS data. Tests that need it write it into a copy.
- **Large photos:** the longest side is 1,024 pixels.
- **Real street view:** the street scenes are ordinary photos, not 360° images.

## Source and licence

`drawn-street.jpg` was drawn for this repository and has its licence. The rest of this section is about the photos.

The photos come from Flickr through the validation set of [Open Images](https://storage.googleapis.com/openimages/web/index.html), and are unchanged copies of the files there. Open Images lists each photo as [CC BY 2.0](https://creativecommons.org/licenses/by/2.0/), but does not guarantee it. `boxes.csv` is an extract of the Open Images annotations, © Google LLC, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The repository's licence covers neither.

A licence from the photographer is not consent from the people in the photo. If someone asks for a photo to be removed, take it out of `sources.csv` and `boxes.csv`, and delete the downloaded copies. For a committed photo, also delete the file and its line in `../SHA256SUMS`; it stays in the git history until that is rewritten.
