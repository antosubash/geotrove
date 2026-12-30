# Maps, stories and dashboards

[All tasks](../guide.md)

A map puts several datasets on top of each other. A story is a text in sections, and the map follows it. A dashboard shows numbers, charts, texts and a map on one page. All three start under **Maps** as a draft that only you see. **Publish** shows it in a project.

![Your maps, stories and dashboards](images/presentations.jpg)

## Make a map

Choose **Map** and create the draft, or choose **Use in a map** on a dataset's page. **Add a dataset**, then order the datasets, name them, choose their parts, colours and opacity, and set the view that the map opens with. The draft is saved as you go.

![Editing a map](images/map-editor.jpg)

![A published map](images/map.jpg)

<img src="images/map-phone.jpg" alt="A published map on a phone" width="260">

A reader gets only the datasets that they may open anyway. **Publish** tells you before if some readers will not see all of it.

When a dataset on the map has a newer version, the editor says so under that dataset and offers it. If the newer file is a table without places, the editor says that it has no map, and the map stays on the version it has.

## Tell a story

Choose **Maps**, create a story and add its datasets. Then add sections. Each section has a text and can hold one chart from the rows of a dataset and one photo. The chart can be of a dataset on the map, or of any other with rows, such as a table without places. The photo is one of a collection that you may open, and shows its licence and credit; describe what is in it for those who cannot see it. Readers get only the photos that they could open in the collection, and a photo that is withheld, reported, deleted or waiting for a new check is gone from the story at once. Before publishing, you see which photos some readers will miss. Move the map in the section to the place that it should show, choose **Use this view**, and switch the layers that readers see there. Publish the story in a project when it is ready. Readers scroll through the text, and the map follows. A link copied while reading opens the story at that section.

![Editing a story](images/story-editor.jpg)

<img src="images/story-phone.jpg" alt="A story on a phone" width="260">

## Build a dashboard

Under **Maps**, choose **Dashboard** and create the draft. **Add a number or chart** takes a dataset with rows, such as a GeoPackage or a table without places, and then asks what to show and how: one number, bars or a line. **Add a text** and **Add a map** put those beside them. Give each tile a heading and half or the full width, and order them with the arrows. On a phone they stand below each other, except two numbers of half the width, which share a row. The draft is saved as you go.

A line can run along the values of one column, such as a column of years, or across several columns, such as one for each year. For a table with a column for each year, this is chosen for you, and you can change it, or take only some of the years.

**Only some rows** narrows one chart, for example to one country or to what was measured after a date. Add a condition: a column, what it has to be, and a value. A row is counted if it fits all conditions. Readers see under the chart which rows it counts. Charts in stories can do the same.

**Choice for readers** lets a reader narrow the whole dashboard, for example to one country. Pick a column, tick up to 20 of its values, and check for each other dataset which column holds the same values. Choosing one narrows the charts and the map together, and the address of the page keeps it. A chart of data without such a column says that the choice does not count for it. Only readers who may open the dataset that the values come from get the list.

**Publish** shows it to whoever sees the project that you choose. A reader gets only the tiles about data that they may open anyway, and the others move up. The page can be printed.

![Editing a dashboard](images/dashboard-editor.jpg)

![A published dashboard](images/dashboard.jpg)

## Show it on another website

### A dataset's map

Anyone who may see a public dataset can put its map into a web page. Open the dataset page, choose a height under **Show on another website**, copy the lines of HTML and paste them into the page. The frame shows the map with its legend, the time slider of a NetCDF file, the title and a link to the dataset. It sets no cookie, and visitors see what a guest sees, also when they are signed in.

A NetCDF file with a time slider needs the height 600 to show everything without scrolling.

The language is the institute's. Add `?lang=en` or `?lang=de` to the address to choose one. When the dataset stops being public, the frame stops showing the map.

### A map, a story or a dashboard

A published map, story or dashboard that everyone may see can also be put into a web page. Open its page, choose a height under **Show on another website**, copy the lines of HTML and paste them into the page. Visitors see what a guest sees, also when they are signed in, so a dataset that only some people may open is left out.

A story scrolls inside its frame, with buttons at the bottom that lead through its sections. Give it a height of at least 600 pixels, so that its map stays in view. `?lang=` chooses the language, as for the map of a dataset.
