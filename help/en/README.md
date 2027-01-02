# Pigoune user guide

*[Version française](../fr/README.md)*

Pigoune keeps all your graphic assets (icons, logos, illustrations) in one tidy library. This guide shows you how to use it, from your first import to the advanced settings.

<img src="../../data/screenshots/01.png" alt="The main window of Pigoune: the sidebar with collections and tags, a grid of icons and the details of the selected asset" width="800">

## Contents

**Discover**

- [Getting started](#getting-started): create a library and bring assets in
- [Organizing](#organizing): collections, tags and favorites
- [Finding assets](#finding-assets): search, filters and smart collections
- [Looking at assets](#looking-at-assets): the grid, the mosaic, the list and the detailed preview

**Use**

- [Reusing assets](#reusing-assets): drag, export, convert, wallpapers
- [Capturing and annotating](#capturing-and-annotating): screenshots and annotations
- [Trash and undo](#trash-and-undo): fix any mistake

**Go further**

- [Your library](#your-library): backup, storage, health, duplicates, export
- [Preferences](#preferences): the settings
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Questions and answers](#questions-and-answers)

## Getting started

> [!NOTE]
> A **library** is a folder where Pigoune keeps a copy of your assets. Create one, then import your files into it.

### Create a library

You can create as many libraries as you like, for example one per project or per client.

1. On the welcome page, choose **New Library…**.
2. Give the library a name.
3. Pick where to save it.

To open an existing library, choose **Open Library…**.

### Switch between libraries

Pigoune reopens the last library you used every time it starts, unless you turn off **Reopen the Last Library** in the preferences.

While a library is open, the main menu lets you:

- choose **New Library…** or **Open Library…** to switch to another one;
- choose **Close Library** to go back to the welcome page, which Pigoune also shows at the next start.

#### Recent libraries

**Recent Libraries** in the main menu lists the last libraries you opened, five by default. The welcome page shows them too, so you can reopen one in a click. A library whose folder is not available, for example on an unplugged drive, stays in the list.

To clean up the list, click the cross next to a library on the welcome page, or choose **Clear the List** there or in the menu. Only the list changes: the libraries themselves are kept.

### Import assets

There are five ways to bring assets in.

| Way | How |
|---|---|
| **Import menu** | Click **+** at the top of the sidebar, then choose **Import Files…** or **Import Folder…**. <kbd>Ctrl</kbd>+<kbd>I</kbd> opens **Import Files…** directly. |
| **Drag and drop** | Drag files or folders from Files, the GNOME file manager, onto the window, or onto **All**, **Unclassified** or a collection in the sidebar. |
| **Copy and paste** | Copy files in Files, or an image (a screenshot, an image from a web page), then press <kbd>Ctrl</kbd>+<kbd>V</kbd> or choose **Paste** in the **+** menu. |
| **From a web page** | Drag an image from a web page onto the window, or onto a collection in the sidebar. |
| **Open With** | In Files, right-click one or more images, then choose **Open With Pigoune**. They join the library, outside any collection, in **Unclassified**. |

A pasted image is named **Pasted image** followed by the date and time; you can rename it afterwards.

With **Open With**, Pigoune opens if needed and shows the usual import report. If no library is open yet, the images wait until you open or create one. Pigoune appears in **Open With** for the kinds of files it imports, except PDF, so that it is never offered as a PDF reader: drag PDF files in instead. It never becomes the default application unless you choose it.

<details>
<summary>What the browser hands over</summary>

Pigoune keeps what the browser gives it: the original file with Chrome or Brave, a PNG copy of the image with Firefox. It names the asset after the file name the browser suggests. If the drop holds no image, a message says so.

When the browser also gives the web address of the image, Pigoune writes it in the **Source** of the asset, as long as that field is empty. Whatever follows a `?` in the address is left out, since it can hold private information. Nothing is downloaded.

</details>

#### What Pigoune accepts

| Topic | Rule |
|---|---|
| **Formats** | SVG, PNG, JPEG, WebP, AVIF, HEIC, JPEG XL, GIF, TIFF, BMP, ICO, PSD, Krita (KRA), OpenRaster (ORA), macOS icons (ICNS), compressed SVG (SVGZ), TGA, DDS, QOI, OpenEXR (EXR), Radiance (HDR), GIMP (XCF), PDF, EPS and Adobe Illustrator (AI). |
| **Checks** | Every image is checked before it is imported. A damaged file, or one that cannot be shown, is listed and refused. Files in other formats are left out, and the import report names them (the first 100) under **Show Files in Other Formats**. |
| **Duplicates** | A file already in the library is never copied twice. If it is in the trash, importing it takes it out of the trash. |
| **Folders** | When you import a folder, it becomes a collection, and so do its subfolders that hold images. Hidden files, symbolic links and other Pigoune libraries found inside are left out. So are Eagle libraries: export their images from Eagle, then import the exported folder. Image files taken from inside another Pigoune library can be imported, but their tags, credits and favorites do not follow. |

HEIC photos are shown when the system can decode them. The Flatpak package and the AppImage always can.

For Photoshop files (PSD), Pigoune shows the merged image that Photoshop saves in them. The layers are not shown, transparent areas stay transparent, and the file itself is kept untouched. Pigoune reads the usual kinds, in RGB, grayscale, CMYK or indexed colors, with 8 or 16 bits per channel. CMYK colors are converted in a simple way, so they can look a little different from Photoshop. A PSD that Pigoune cannot draw, such as a 32-bit one, or one saved without **Maximize Compatibility** in Photoshop (it then holds no merged image), is still imported: it shows a placeholder, a generic picture, and the preview says why. A damaged PSD is refused.

For Krita (KRA) and OpenRaster (ORA) files, Pigoune shows the merged image they contain, or their small preview when they have none. The layers are not shown and the file stays untouched.

For these three formats, a copy, an export or a wallpaper uses the merged image, and dragging the file out gives the file itself.

For a macOS icon (ICNS), Pigoune shows the largest image in the file and lists the sizes it contains. Old icons, limited to 128 pixels, are supported too. A file that contains no known kind of image is still imported, with the same placeholder. A compressed SVG (SVGZ) stays sharp at any size, like an SVG.

Texture and render files (TGA, DDS, QOI, EXR and HDR) are drawn by the system. TGA files are hard to recognize for certain, so Pigoune only accepts one when it looks valid and its name ends in `.tga`. A DDS file must use one of the common compressed formats (DXT). EXR and HDR images can be brighter than a screen can show: their brightest areas may lose detail. A file the system cannot draw is refused like any image that cannot be shown.

GIMP files (XCF) hold no merged image, so Pigoune draws them itself from their layers, groups and masks, with the blend modes GIMP uses (Multiply, Screen, Overlay and the others). A few rare features are not reproduced, such as the Color Erase and Dissolve modes and the non-destructive filters of GIMP 3: the preview then tells you it is approximate. The file stays untouched, and a copy, an export or a wallpaper uses the drawn image.

PDF, EPS and Adobe Illustrator (AI) files are drawn by Ghostscript, a separate program that only reads the file it draws and cannot change any of your files. It is included in the Flatpak and the AppImage; the DEB and RPM packages normally install it along with Pigoune. If it is missing, these files cannot be shown. Only the first page is shown (the number of pages is in the details). It is redrawn as you zoom, like an SVG, so it stays sharp until a very strong zoom: a PDF page has a white background, an EPS or AI drawing a transparent one. A password-protected PDF is imported but cannot be shown, and the preview says so. A damaged file is refused.

When you import into a collection a file that is already in the library, the existing asset is added to that collection and stays in the others. If it was in the trash, it is restored and then belongs to that collection only.

> [!TIP]
> Your original files are never modified or moved. You can delete them once they are imported.

#### Where the files go

Files are imported into the view you are looking at.

| View | What happens |
|---|---|
| **All** and **Unclassified** | The files are kept without a collection. |
| A selected collection | The collection receives them. |
| Favorites, tags, smart collections, Trash | They only show assets, so importing is turned off. |

*See also: [Organizing](#organizing), [Your library](#your-library).* · [Back to contents](#contents)

## Organizing

Collections, tags and favorites keep your library tidy. Use the ones that match the way you think.

### Collections

Collections work like folders, and can contain other collections. Opening a collection also shows the assets of its sub-collections.

#### Create and manage

Create a collection with the **+** button next to **Collections** in the sidebar.

Then right-click it to create a sub-collection, rename it (<kbd>F2</kbd>), customize it, move it with **Move to…** (into another collection or to the top level), export it with **Export the Collection…** or delete it. The right-click menu of a tag works the same way, without **Customize…** or the export.

| To… | Do this |
|---|---|
| **Customize** | Right-click, choose **Customize…**, pick a color and an icon, then **Save**. **Default** brings back the gray folder. |
| **Reorder** | Drag collections in the sidebar, or sort them by name or creation date with the **⋮** button next to **Collections**. |
| **Fold** | Click the title of a sidebar section, or press <kbd>Enter</kbd> when it has the keyboard focus. Pigoune remembers which sections are folded. |

**Unclassified** lists the assets that belong to no collection.

#### Put assets in collections

| To… | Do this |
|---|---|
| **Move** assets into a collection | Drag them onto it from the grid, or use **Collections**, then **Move to a Collection…** in the right-click menu, from **All**, **Unclassified** or a collection. |
| **Add** them and keep them where they are | Hold <kbd>Ctrl</kbd> while dragging, or use **Add to a Collection…** in the right-click menu. The collections you used last come first, and typing a new name offers to create the collection with these assets in it. |
| **Remove** them from the collection you are looking at | Use **Collections**, then **Remove from the Collection “…”** in the right-click menu, which shows the name of the collection. |
| **Remove** them from every collection | Use **Collections**, then **Remove from All Collections** in the right-click menu, or drag them onto **Unclassified**. If the collection on screen is their only one, the menu only offers **Remove from the Collection “…”**. |

An asset can belong to several collections. Removing it from one keeps it in the library and in its other collections.

When you move an asset from **All** to a collection, it leaves all its other collections: hold <kbd>Ctrl</kbd> to keep them. When you drag it from a collection, it only leaves that one and its sub-collections. From **Favorites**, a tag, a smart collection or a search widened to **Everywhere**, dragging only adds it to the new collection.

While you drag, the pointer shows what you are doing: a plain arrow for a move, a **+** for an addition. It changes as soon as you press or release <kbd>Ctrl</kbd>.

> [!WARNING]
> When you delete a collection, its sub-collections are deleted too, and the assets that only belonged to them go to the trash. Assets that also belong to another collection stay there.

#### Put a collection in your own order

<img src="../../data/screenshots/18.png" alt="A fox illustration dragged between two others in a collection, with a blue line showing where it will go" width="720">

1. Open a collection, then choose **Custom Order** in the menu of the sort button. The order on screen is kept as a starting point.
2. Drag the assets where you want them, in the grid, the mosaic or the list: a blue line shows where they will go. Several selected assets move together.

Without the mouse, use **Move Earlier** and **Move Later**, under **Collections** in the right-click menu, or <kbd>Alt</kbd>+<kbd>←</kbd> and <kbd>Alt</kbd>+<kbd>→</kbd>.

Each collection has its own order, and the other views keep theirs. New assets go to the end. Choosing another sort puts your order aside without losing it: choose **Custom Order** again to return to it. Every move can be undone.

### Tags

A tag is a keyword that describes an asset. Tags can be nested, like *Subject › Animals › Goat*.

#### Write and add tags

A tag is a single word of up to 20 characters. To join several words, use a hyphen (*flat-design*).

A space or a comma ends the tag you are typing, so you can enter several at once.

| To add tags… | Do this |
|---|---|
| **From the details panel** | Click the **+** button next to the tags. |
| **From the menu** | Choose **Add a Tag…** in the right-click menu. |
| **By dragging** | Drag assets onto a tag in the sidebar. |

While dragging, hold the assets for a second over a tag that has sub-tags: its sub-tags open, so you can drop the assets on one of them. The sidebar goes back to where it was afterwards.

#### Browse tags in the sidebar

The sidebar shows tags as pills with their number of assets.

- Click a pill to see all its assets.
- Right-click it to rename or delete it.
- Beyond twelve tags, **+ N others** shows the rest.

If you give a tag the name of another tag at the same level, Pigoune offers to merge them.

#### Nested tags

Type a path with a slash, for example `animals/goat`, to create or reuse each level. Each level is a single word of up to 20 characters.

| What | How it works |
|---|---|
| **Suggestions** | Typing `animals/` suggests its sub-tags, and every suggestion shows its parents. |
| **Plain name** | A plain name ended with <kbd>Enter</kbd>, <kbd>Space</kbd> or a comma reuses that tag wherever it is. If several tags share it, pick one in the list. |
| **Same name** | The same name can exist in two different branches, but not twice at the same level. |
| **Search** | Searching a parent’s name also finds the assets of its sub-tags. |

<img src="../../data/screenshots/10.png" alt="Tags nested level by level in the sidebar, with the path Tags, subject, animals above the pills" width="720">

#### Move around nested tags

The Tags section of the sidebar always mirrors what the grid shows.

| Gesture | Result |
|---|---|
| Click the name of a pill | The grid shows that tag with the assets of its sub-tags, and its sub-tags open in the sidebar. |
| Click the path above the pills | You go back up to that level. **Tags** returns to the first level and shows the whole library again. |
| Choose anything else in the sidebar | The Tags section goes back to the first level. |

The search label and the messages name a tag with its full path, for example *subject › animals*. If some of the assets you had selected are not in the new view, a short message says how many.

#### Reorganize tags

Right-click a tag, or press and hold it on a touch screen, for **New Sub-tag…**, **Rename…**, **Move to…**, **Merge into…** and **Delete…**. You can also drag a pill onto another tag, onto a level of the path, or onto **Tags** to move it.

Every change can be undone. When you delete a tag that has sub-tags, you choose to delete them too or to move them up one level.

<details>
<summary>If you delete the tag you are looking at</summary>

Pigoune shows its parent instead, and undoing brings you back to the tag.

</details>

> [!NOTE]
> If you used a version of Pigoune older than 2.5, your existing tags became first-level tags and nothing was lost.

### Favorites

Favorites have their own entry in the sidebar. To add an asset to them:

- click the star next to its name in the details panel;
- press <kbd>Ctrl</kbd>+<kbd>D</kbd>;
- or drag assets onto **Favorites** in the sidebar.

### Names, notes and credits

In the details panel:

| What | How |
|---|---|
| **Rename** | Click the name of the asset, or press <kbd>F2</kbd>. |
| **Note and Credits** | Write a note and record the source, the license and the author, which is handy when you reuse the asset later. |
| **File** | Shows when the asset was added, the name of the original file and, when known, the dates the file was created and last modified. |
| **Quick actions** | Under the name, **Open With…**, **Copy** and **Export…** act on the asset directly. |

Click the title of a section to fold or unfold it. The title also shows a short summary. Pigoune remembers which sections are open.

### Several assets at once

Select several assets with <kbd>Ctrl</kbd>+click, <kbd>Shift</kbd>+click, a rectangle drawn from an empty area of the grid, or <kbd>Ctrl</kbd>+<kbd>A</kbd>.

The details panel then shows a summary and lets you change the favorites, tags, source, license and author of all of them. Dragging and the right-click menu work on the whole selection.

#### Fill in the source, license and author

The details panel of a selection shows **Source**, **License** and **Author**. A value shared by all the assets is displayed. Otherwise the field is empty and its title says *different values*.

- Type a value and press <kbd>Enter</kbd>, or leave the field: it replaces the one of every selected asset. A message confirms it, with an **Undo** button.
- A field you do not touch changes nothing.
- To empty a field with different values, first type a value, confirm it, then erase it.

The note is not there: it is filled in asset by asset.

#### Rename several assets

Press <kbd>F2</kbd>, or right-click and choose **Rename N Assets…**, to rename all the selected assets at once. A window offers three modes:

<img src="../../data/screenshots/16.png" alt="The window to rename eight assets in Number mode, with the base name, the separator and a preview of the new names" width="720">

| Mode | What it does |
|---|---|
| **Replace** | Replaces a piece of text in every name. Choose the **Text to Find**, the **Replace With** text and whether to **Match Case**. |
| **Add** | Adds a **Text to Add** before or after each name (**Position**). |
| **Number** | Gives every asset the same **Base Name** and a number, placed before or after the name (**Position**). Choose the **Separator**, the number to **Start At** and how many **Digits** to use (zeros fill the gap, such as *001*). Turn on **Keep the Current Names** to keep each name and only add the number to it. |

The **Preview** lists each name before and after the change, and says how many assets will be renamed. **Rename** is turned off if a name would become empty. Two assets may end up with the same name.

Only the name shown in Pigoune changes, never the original file. One <kbd>Ctrl</kbd>+<kbd>Z</kbd> undoes the whole renaming, and <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd> does it again.

> [!TIP]
> A tag carried by only some of the selected assets has a dashed outline and its count (such as 2/5). Click its name to open it, or the small **+** next to it to add it to all of them.

*See also: [Finding assets](#finding-assets), [Trash and undo](#trash-and-undo).* · [Back to contents](#contents)

## Finding assets

Search by words, narrow the grid with filters, and save a search that keeps itself up to date.

### Search

Click the search field, press <kbd>Ctrl</kbd>+<kbd>F</kbd>, or simply start typing.

Pigoune searches names, tags, notes, sources, licenses and authors. It also searches the name the file had when you imported it, without its extension, and the names of the collections that hold the asset, parents included: typing the name of a client finds everything in their collection. It ignores case, accents and ligatures (*coeur* finds *cœur*), and a word can match just part of a longer word: `cat` also finds *category*.

The search does not look at the format. To keep only SVG files, for example, use the **Filters** button.

#### Text in images

Pigoune can also search the text inside your images.

To do so, turn on **Preferences › Behavior › Search the Text in Images** and, under **Languages to Read**, choose the languages of that text. Pigoune then reads your images quietly in the background, more slowly while you are using it, and only on your computer: nothing is sent anywhere.

The progress is shown by the small bar above **Trash**, in the sidebar, and in **Manage Library**, under **Overview**. New results appear in the current search as images are read. To read every image again, use **Read Again…** under **Storage**.

When you select an image, the **Text in Image** section of the details shows what was read, so you can see why it was found, select the text and copy it.

Annotated images are read as you see them, with their annotations and their crop. The text you type in an annotation is found too, and Pigoune reads the image again each time you save its annotations. Text that you blurred, pixelated, covered or cropped out is no longer found.

- Words of four letters or more are also found inside longer words. Shorter ones are only found at the start of a word, so that `art` does not find *party*.
- Printed text is read well, even when it is small, slightly tilted, slightly blurred, in shadow, or light-colored on a dark background. Handwriting, decorative letters and very blurred or strongly distorted text are often missed. When Pigoune is not sure of a word, it leaves it out rather than show a wrong one.
- An image that only holds one or two letters or digits, such as `A4` or `42`, counts as having no text: lone letters are too often seen by mistake in photos.
- Choose only the languages you need: each one makes the reading slower. The language of the interface is trusted first when it is one of them. Changing the choice reads every image again.
- When you turn the option off, the text already read in the open library is erased after about ten seconds, as soon as you stop using Pigoune for a moment. The text read in your other libraries is erased the next time you open them. Your images, annotations and tags are not touched. If you turn the option on again later, every image is read again.
- The feature is off by default. The Flatpak and the AppImage contain everything it needs. The DEB and RPM packages normally install Tesseract and its languages along with Pigoune; if the setting is grayed out, install them from your distribution. These packages use lighter language files than the Flatpak and the AppImage, so they misread a little more often.
- Until you turn on the search in the text of images, the first search without results offers to do it on the spot. After that, a short line reminds you where the option is.
- Only the first page of a PDF, EPS or Illustrator file is read.
- The reading pauses while the computer is saving power, and resumes by itself afterwards.
- A backup does not contain the text that was read: a restored library reads its images again.
- An image whose file cannot be reached, or that takes too long to read, is skipped and tried again later.

#### Where it looks

A small label at the start of the search field says where Pigoune looks: **Everywhere**, or the name of the entry selected in the sidebar. Click it to choose **In the Whole Library** or **In** followed by the name of the entry.

- When you choose an entry in the sidebar while a search is looking everywhere, the grid shows that entry with your search applied inside it. Typing again widens the search as before.
- In **All**, the trash and smart collections, the label stays without a menu, because the search never looks anywhere else.

In a narrow window, the field gives way to a magnifier button at the top right. Click it, press <kbd>Ctrl</kbd>+<kbd>F</kbd> or start typing: a full-width search bar opens under the title bar, with the same label and the **Filters** button. <kbd>Esc</kbd> closes it and clears the search.

#### Several words

| You type | Pigoune finds |
|---|---|
| `logo goat` | Assets containing *logo* **and** *goat*, even in different places |
| `logo, goat` | Assets containing *logo* **or** *goat* |
| `red logo, goat` | Assets containing both *red* and *logo*, or else *goat* |
| `logo -goat` | Assets containing *logo*, **except** those containing *goat* |
| `#cat` | Assets with exactly the tag *cat*, or one of its sub-tags, and not *category* |
| `logo -#cat` | Assets containing *logo*, **except** those with the tag *cat* |

A **space** means *and*, a **comma** means *or*. Commas split the search into groups: an asset is found as soon as it contains all the words of one group, wherever those words are. For example, *logo* can be in the name and *goat* in a tag.

The **hyphen** only counts right at the beginning of a word: *key-ring* stays an ordinary word. If no tag has the name typed after **#**, Pigoune searches that text as it is, for example a color code such as `#ffcc00`.

#### Word pills

With two words or more, the words appear as pills under the search field, joined by **and** or **or**. A word left out by a hyphen shows even on its own, as *without goat*.

- Click an **or** to join the two neighboring groups.
- Click an **and** to split the group in two at that point.
- Click the cross of a pill to remove its word.

In `red logo, goat`, clicking the **or** gives `red logo goat` (all three words are required). Clicking the **and** gives `red, logo, goat` (any one is enough).

The same pills appear under **Words to Find** in the smart collection window. A search uses at most 8 words: any further words are ignored, and the pills say so.

### Filters

The **Filters** button narrows the grid by type, favorites, color, orientation and import date. It also finds the assets that still lack a tag or a license, and the images you annotated. Filters combine with your search and with each other.

<img src="../../data/screenshots/02.png" alt="The Filters menu open over the grid, with the types, the orientations and a row of colors" width="720">

#### Types and favorites

Tick one or several formats to keep only those, for example SVG. **Favorites Only** keeps your favorites.

#### Colors

Pigoune notes the main colors of each asset, up to three that each cover at least 15% of the visible image, not counting transparent areas. **Filters** offers thirteen colors: pick red and blue to see the assets that are mainly red or blue.

The last, rainbow swatch opens the GNOME color chooser to pick any color, for example the exact color of a brand. Pigoune then keeps the assets with a main color close to it. Click the swatch again to remove it.

Colors combine with types and favorites: red and SVG together show only the red SVG files.

Once two colors are chosen, **With All These Colors** keeps only the assets that have all of them. Without it, any one is enough.

> [!NOTE]
> When an older library is opened for the first time, its assets are analyzed in the background while you keep working. An asset not analyzed yet matches no color.

#### Orientation and screen size

**Orientation** keeps only the **Landscape**, **Portrait** or **Square** assets. Pick two orientations to see both. An image counts as square when its sides differ by 5% at most.

**Fits My Screen** keeps the images at least as large as the screen Pigoune is shown on, in real pixels, in width and in height, for example 1920 × 1080 or larger. They fill the screen without being enlarged, so without blur. Vector files (SVG, SVGZ, PDF, EPS and AI) are never included.

> [!TIP]
> **Landscape** and **Fits My Screen** together find good wallpapers.

#### Tags, license and annotations

| Box | What it keeps |
|---|---|
| **Without Tag** | Assets that have no tag. When you close the tag window, the ones you just tagged leave the list. |
| **Without License** | Assets with an empty license. A completed asset stays visible until the next change of filter or search, so that you can fill in its other fields in peace. |
| **Annotated** | Images you have annotated. |

#### Import date

Under **Added**, choose **7 Days**, **30 Days** or **This Year** to keep only the latest imports. Click the same period again to remove it.

### Search from GNOME

Press the <kbd>Super</kbd> key (the Windows key on most keyboards) to open the GNOME overview, then type: Pigoune offers the matching assets, with a small preview of each. It searches the same things as the search field in Pigoune.

With the Flatpak, Pigoune is not in the GNOME search at first: open **Settings**, then **Search**, and turn on **Pigoune**. With the DEB and RPM packages, it is there right away. The AppImage does not appear in it.

- Click a result: Pigoune opens on **All** with that asset selected.
- Click the name **Pigoune** above the results: Pigoune opens with your words already typed in the search field.

Pigoune does not need to be open. It searches the library it opens at startup, the last one you used, and only shows assets that are not in the trash. To turn it off again, use the same switch in **Settings**, then **Search**.

### Go to a collection or a tag

Click the target at the top of the sidebar, next to the main menu, or press <kbd>Ctrl</kbd>+<kbd>G</kbd>. Type a few letters of a name, then press <kbd>Enter</kbd>: Pigoune opens that collection, smart collection or tag without searching for it in the sidebar. Type **#** first to see only the tags. Smart collections and tags that you hide in [Preferences](#sidebar-options) are not offered. When a collection or a tag is inside another one, a small gray line under its name tells where. To close the window without choosing anything, click outside it or press <kbd>Esc</kbd>.

### Find where an asset is stored

Look at **Collections** in the **Organization** section of the details panel. Clicking a collection there opens it in the sidebar and highlights the asset. Clicking a tag works the same way.

**Detected Colors** shows the main colors Pigoune found in the asset. To keep only the assets of a color, use the **Filters** button.

### Smart collections

A smart collection is a saved search that keeps itself up to date: it always shows the assets that match its criteria, including the ones you import later. For example, *all my favorite SVG files* or *every landscape image that fits my screen*.

It searches the whole library, or one collection if you prefer, and never the trash. Assets cannot be dropped onto a smart collection, since its content follows its criteria.

<img src="../../data/screenshots/07.png" alt="The window to create a smart collection, with a name, the words to find as pills and the filters" width="720">

#### Create a smart collection

1. Click the **+** button next to **Smart Collections** in the sidebar. The window is filled in with the search and the filters in use, and with **Favorites Only** when **Favorites** is open.
2. Give it a name.
3. Under **Search In**, choose **The Whole Library** or one collection. The collection on screen is already chosen, unless your search covers **Everywhere**. Its sub-collections are searched too.
4. Choose at least one criterion: words to find, or any filter of the **Filters** button, such as a type, a color, **Without Tag** or an import period.

**Words to Find** works like the search field: spaces and commas, and pills whose **and** and **or** split or join the groups. **Fits My Screen** follows the screen Pigoune is shown on when you open the smart collection.

If you delete the collection it searches in, the smart collection stays but shows nothing, and says why. Undo the deletion, or choose another place with **Edit…**.

#### Use and manage

| To… | Do this |
|---|---|
| **Open** it | Click it in the sidebar. You can still search inside it. |
| **Change** it | **Edit…** in its right-click menu, or <kbd>F2</kbd>. |
| **Delete** it | **Delete…**. Only the saved search goes: the assets stay in the library. |
| **Reorder** them | Drag them in the sidebar, or sort them by name or creation date with the **⋮** button next to their title. |

*See also: [Organizing](#organizing), [Looking at assets](#looking-at-assets).* · [Back to contents](#contents)

## Looking at assets

Browse the assets as a grid, a mosaic or a list, then open the detailed preview to examine an asset closely. The three buttons next to the sort button, or <kbd>Ctrl</kbd>+<kbd>1</kbd>, <kbd>Ctrl</kbd>+<kbd>2</kbd> and <kbd>Ctrl</kbd>+<kbd>3</kbd>, switch between the **Grid View**, the **Mosaic View** and the **List View**. Pigoune remembers your choice.

### The grid

- **Size**: change the thumbnail size with the slider or the - and + buttons above the grid (only the buttons remain when the window is not wide enough), with <kbd>Ctrl</kbd>+<kbd>+</kbd> and <kbd>Ctrl</kbd>+<kbd>-</kbd>, or by turning the mouse wheel while holding <kbd>Ctrl</kbd>. The slider sets the smallest size: thumbnails grow slightly so that each row fills the whole width of the window.
- **Sort**: use the sort button to order the grid by date added, name, type, dimensions, size, date created, date modified, tags, collections or favorite. **Reverse Order** in the same menu flips it. In a collection, **Custom Order** lets you [arrange the assets yourself](#put-a-collection-in-your-own-order).
- **Names**: a long name is cut in the middle, so that its beginning and its end stay visible.
- **Position**: when you come back to a view, Pigoune returns to the place where you left it, as long as nothing is searched or filtered and the order is the same.
- **Animations**: animated GIF, PNG and WebP images play when you hover over them, unless your system is set to reduce animations.

### The mosaic

The mosaic shows every thumbnail with its real proportions, packed in rows that fill the width of the window, so wide and tall images sit together without empty margins. It shows no names: hover over a thumbnail to read its name, or look at the details panel.

<img src="../../data/screenshots/14.png" alt="The mosaic showing a collection of wallpapers, wide, tall and square, packed in full rows without margins" width="720">

- **Select**: click, <kbd>Ctrl</kbd>+click and <kbd>Shift</kbd>+click work as in the grid. To select several thumbnails at once, press on an empty area and draw a rectangle; hold <kbd>Ctrl</kbd> to add to the selection.
- **Keyboard**: the arrow keys move between thumbnails (<kbd>Up</kbd> and <kbd>Down</kbd> go to the closest thumbnail in the row above or below), <kbd>Home</kbd> and <kbd>End</kbd> go to the first and last thumbnail, <kbd>Page Up</kbd> and <kbd>Page Down</kbd> move by one screen, <kbd>Space</kbd> opens the preview and <kbd>F2</kbd> renames.
- **Same actions as the grid**: the right-click menu, dragging to a collection or out of Pigoune, and deleting work in the same way.
- **Size and spacing**: the height of the rows (Small, Medium or Large) and the space between thumbnails (Tight, Normal or Spacious) are set in [Preferences](#display). <kbd>Ctrl</kbd>+<kbd>+</kbd> and <kbd>Ctrl</kbd>+<kbd>-</kbd>, or the mouse wheel with <kbd>Ctrl</kbd> held, step through the sizes.

### The list

The list shows one asset per row, with its thumbnail and its details in columns.

<img src="../../data/screenshots/15.png" alt="The list with the Name, Type, Dimensions, Size, Modified, Tags and Favorite columns, the tags shown as small pills" width="720">

- **Columns**: Thumbnail, Name, Type, Dimensions, Size, Date Added and Favorite are shown at first. Right-click a column title to show or hide columns, including **Tags**, **Collections**, **Created** and **Modified**, or to reset them. Drag the edge of a title to resize a column. The width and the choice of columns are remembered.
- **Tags**: they appear as small pills. As many as fit are shown, followed by a count such as **+2**; hover over it to see them all.
- **Dates**: **Created** and **Modified** are the dates of the original file when it was imported, shown without the time. They show a dash for assets imported before Pigoune 4.0, and when the file system does not know the creation date.
- **Sort**: click the title of any column but the thumbnail to sort by it, and click again to reverse the order. The sort button does the same. Assets without tags, collections or a date always come last, and sorting by favorite puts the favorites first.
- **Thumbnail size and row height**: **Thumbnail Size** and **Row Density** are set in [Preferences](#display). <kbd>Ctrl</kbd>+<kbd>+</kbd> and <kbd>Ctrl</kbd>+<kbd>-</kbd>, or the mouse wheel with <kbd>Ctrl</kbd> held, step through the thumbnail sizes.
- **Rows behave like thumbnails**: select with <kbd>Ctrl</kbd>+click, <kbd>Shift</kbd>+click or <kbd>Ctrl</kbd>+<kbd>A</kbd>, open the preview with <kbd>Space</kbd> or a double-click, rename with <kbd>F2</kbd>, use the same right-click menu, and drag rows out of Pigoune or onto a collection in the sidebar. Animated images play when you hover over a row.
- **Footer**: a line under the list gives the number and the total size of the assets shown, and of those selected. Turn it off with **Show the List Footer** in **Preferences**.
- **Keyboard**: <kbd>Shift</kbd>+<kbd>Tab</kbd> goes from the rows to the column titles. The arrow keys move between titles, <kbd>Enter</kbd> sorts, <kbd>Menu</kbd> or <kbd>Shift</kbd>+<kbd>F10</kbd> opens the columns menu and <kbd>Tab</kbd> goes back to the rows.

### The detailed preview

Press <kbd>Space</kbd> or double-click an asset to open the detailed preview. A double-click opens the default application instead if you turned that setting on in **Preferences**. Press <kbd>Space</kbd> or <kbd>Esc</kbd> to go back.

<img src="../../data/screenshots/03.png" alt="The detailed preview of a rocket illustration, with a strip of thumbnails at the bottom" width="720">

#### Zoom and move

| To… | Do this |
|---|---|
| **Zoom** | Use the mouse wheel, a two-finger pinch, or <kbd>+</kbd> and <kbd>-</kbd>. |
| **Switch between the actual size and the fitted view** | Double-click the image. |
| **Fit the window** | Press <kbd>0</kbd>. |
| **Show the actual size** | Press <kbd>1</kbd>. |
| **Move a zoomed image** | Drag it to examine any part of it, or use <kbd>Shift</kbd> and the arrow keys. |
| **Change the background** | Use the **Background** button of the top bar. **Next Background Behind the Images** can also be given a shortcut in the preferences; outside the preview, it changes the background of the thumbnails. |

#### Go from one asset to the next

- Use the arrow keys, the arrow buttons that appear when you move the mouse, or a two-finger swipe. <kbd>Home</kbd> and <kbd>End</kbd> jump to the first and last asset.
- A strip of thumbnails at the bottom shows the neighboring assets: click one to show it. It is hidden in full screen and in narrow windows. Turn it off with **Show Thumbnail Strip** in the zoom menu.
- Press <kbd>F11</kbd>, or choose **Full Screen** in the zoom menu, to fill the screen. The top bar comes back when you move the mouse or press <kbd>Tab</kbd>, and <kbd>Esc</kbd> leaves full screen.
- When you browse several selected images of the same dimensions, the zoom and the place are kept from one to the next, to compare the same detail.

#### Act on the asset

- The **Open With…**, **Copy** and **Export To…** buttons of the top bar act on the asset shown.
- **Show Details** opens the details panel next to the asset, to tag it, file it or add a note without leaving the preview. Pigoune remembers whether it is open.
- The star next to the back button adds the asset to your favorites.
- <kbd>Delete</kbd> moves the asset to the trash, and the preview moves on to the next one.

A right-click on the image offers **Open With…**, **Show in Files**, **Annotate…**, **Copy**, **Export To…**, **Convert and Export…**, **Frame and Set as Wallpaper…**, **Add to Favorites**, **Add to a Collection…** and **Move to Trash**.

#### Check icons and pixels

- A dashed outline shows the real edges of the image, transparent margins included. Turn it off with **Show Image Bounds** in the zoom menu.
- At a zoom of 800% or more, a light grid separates the pixels of images, which helps to check icons and pixel art. Turn it off with **Show Pixel Grid** in the zoom menu.
- For an ICO file holding several sizes, buttons below the image show each size as it was drawn (16, 32, 48, 256…).

#### Animations

For an animation, a bar below the image pauses and resumes it, steps through it frame by frame, and shows which frame is displayed.

From the keyboard, <kbd>K</kbd> pauses or resumes, and <kbd>,</kbd> and <kbd>.</kbd> show the previous and next frame.

*See also: [Reusing assets](#reusing-assets), [Keyboard shortcuts](#keyboard-shortcuts).* · [Back to contents](#contents)

## Reusing assets

Take your assets out of Pigoune, or turn them into something else: a copy, an export, a wallpaper.

### At a glance

| I want to… | How | Details |
|---|---|---|
| Use an asset in another application | Drag it from the grid | [Drag and copy](#drag-and-copy) |
| Copy an asset | <kbd>Ctrl</kbd>+<kbd>C</kbd>, then paste | [Drag and copy](#drag-and-copy) |
| Save assets in a folder | **Export To…** | [Export to a folder](#export-to-a-folder) |
| Save a collection as folders | **Export the Collection…**, in the right-click menu of the collection | [Export to a folder](#export-to-a-folder) |
| Save the whole library as folders | **Manage Library**, **Export** tab | [Export to a folder](#export-to-a-folder) |
| Change the format or the size | **Convert and Export…** | [Convert and export](#convert-and-export) |
| Edit an asset in another application | **Open With…** | [Open and locate](#open-and-locate) |
| Add the next version of a file | **Add a New Version…** | [Add a new version](#add-a-new-version) |
| See the file on disk | **Show in Files** | [Open and locate](#open-and-locate) |
| Find look-alikes | **Find Similar…** | [Find similar assets](#find-similar-assets) |
| Make a wallpaper | **Frame and Set as Wallpaper…** | [Wallpapers](#wallpapers) |

Except for dragging and for exporting a collection or the whole library, these actions are in the right-click menu of an asset.

### Drag and copy

Drag assets from the grid into any application: a text editor, a design tool, a web page… Pigoune hands over a copy named after the asset.

With many large assets, or on a slow disk, the pointer may show that Pigoune is busy preparing the copies: keep the button pressed until it changes, then drop.

To copy assets instead, press <kbd>Ctrl</kbd>+<kbd>C</kbd> and paste them elsewhere. A small SVG drawing is copied as an image of at least 512 pixels, so that it stays sharp.

<details>
<summary>If a move pointer appears</summary>

Some applications, such as Files, may show a move pointer. Only the copy that Pigoune hands over is moved, never the asset in your library.

</details>

### Export to a folder

Choose **Export To…** in the right-click menu, then a folder. Existing files are never overwritten. A window shows the progress and lets you cancel; the files already copied stay in the folder.

To export a single collection, right-click it in the sidebar and choose **Export the Collection…**. Pigoune creates a folder named after it, with one subfolder for each sub-collection, and puts the original files inside, by the same rules as for the whole library.

To export the whole library as ordinary folders, use the **Export** tab of **Manage Library** (see [Export the whole library](#export-the-whole-library)).

### Convert and export

Change the format and the size while you export. Choose **Convert and Export…** in the right-click menu, then:

1. Pick PNG, JPEG, WebP, AVIF or ICO.
2. Set the options below.
3. Choose a folder.

<img src="../../data/screenshots/04.png" alt="The Convert and Export window set to the ICO format, with the sizes to include" width="720">

#### Format options

| Option | Effect |
|---|---|
| **Quality** | JPEG and AVIF offer a quality setting. |
| **Background** | A background color fills the transparent areas. JPEG always uses one, since it has no transparency. |
| **Icon Sizes** | Tick the sizes to include (16, 32, 48 and 256 by default). They all go into a single icon file. Sizes larger than a pixel image are skipped. |
| **Several Sizes** | For PNG only. Gives one file for each size you tick, such as `logo-32x32.png` and `logo-256x256.png`. The size is that of the longest side, and sizes larger than a pixel image are skipped. |

The other formats keep transparency, unless you turn off **Keep Transparency** to use a background color too.

#### Size options

| Option | Effect |
|---|---|
| **Width and height** | In pixels or as a percentage. 100% keeps the original size. |
| **Keep Proportions** (the padlock) | When the padlock is closed, proportions are kept: changing one side updates the other. Open it to stretch an image freely. |
| **Keep Small Images as They Are** | Shown when you export several images with a size in pixels. An image smaller than that size keeps its own instead of being enlarged. SVG images always take the size you ask for. This option is on each time the window opens: turn it off to enlarge the small images too. |
| **Size of My Screen** | Fits several images to your screen at once: each image takes exactly the size of the screen Pigoune is shown on, for example 1920 × 1080. |
| **Fill the Screen** | Centers the image, covers the whole screen and crops what does not fit. |
| **Whole Image** | Keeps the whole image and fills the empty bands with the background color, or leaves them transparent when transparency is kept. |

With the padlock closed, each image keeps its proportions. When you export several images with a size in pixels, they all get the same longest side, even when they do not all have the same shape, except the small ones, which keep their own size unless you turn off **Keep Small Images as They Are**. The size shown at first is that of the first image: to keep the size of each one, choose **%** and 100. As a percentage, each image is resized from its own size.

<details>
<summary>Good to know</summary>

- SVG images stay sharp at any size; an enlarged pixel image becomes blurry.
- A resized file carries its size in its name, such as `logo-512x384.png`.
- From the preview, an animation paused on a frame exports that frame, named for instance `spinner-frame-3.png`.
- Pigoune remembers your format, quality, transparency, background, icon sizes and unit for the next export, while the size always starts from the original.
- The original stays untouched in the library, and existing files are never overwritten.

</details>

### Open and locate

| To… | Do this |
|---|---|
| **Open** an asset in another application, such as an image editor | Choose **Open With…**. The application receives a copy. |
| **Find the file on disk** | Choose **Show in Files**. Your file manager opens on the file stored in the library. For an annotated image, it opens on a copy of the annotated image. |
| **Find the untouched original** of an annotated image | Choose **Show Original**. Your file manager opens on the original stored in the library. |

Your library stays untouched: the other application works on a temporary copy. To keep your changes, save them **in another folder**, such as Pictures, then import that file. If you save into the temporary copy by mistake, Pigoune does not delete it, but it does not appear in your library.

> [!WARNING]
> The file shown by **Show Original**, and by **Show in Files** for an image that is not annotated, is the real file. Do not move, rename or edit it from there: the check in the **Health** tab would point it out. For an annotated image, **Show in Files** shows only a copy, which Pigoune does not use.

### Add a new version

A logo came back corrected? Choose **Add a New Version…** in the right-click menu of the old one, then the new file. It becomes an asset of its own, with the tags, collections, author, license and source of the old one. The note, the favorite star and the annotations are not copied, and the old version does not change.

If both files have the same name, the new asset is named `logo (2)`. If the file is already in the library, no copy is added and a message names the asset that holds it. If that asset was in the trash, it comes back.

### Find similar assets

Choose **Find Similar…** in the right-click menu of a single asset. A window lists the assets that look like it, closest first, even in another format or size.

Each one is marked **Almost identical**, **Very close** or **Similar**. Within each of these levels, the assets whose colors are closest come first. Choosing one shows it in **All**.

> [!NOTE]
> If the asset has not been analyzed yet, or its image is too plain to compare (a single color, or nothing visible), the window says so.

### Wallpapers

Frame any image and set it as your wallpaper. Choose **Frame and Set as Wallpaper…** in the right-click menu of the grid or of the preview.

#### Frame the image

A large window shows a virtual screen at the real resolution of the screen Pigoune is shown on, for example 1920 × 1080, with the image framed the way GNOME would.

| To… | Do this |
|---|---|
| **Move** the image | Drag it. |
| **Zoom** | Use the mouse wheel, the slider, or <kbd>+</kbd> and <kbd>-</kbd>. |
| **Adjust** | Use the arrow keys (<kbd>Shift</kbd> moves further). |

Three buttons set the framing:

| Button | Effect |
|---|---|
| **Fill** | Returns to GNOME’s own framing. |
| **Whole** | Shows all of the image. |
| **100%** | Shows one pixel of the image per pixel of the screen. |

<img src="../../data/screenshots/09.png" alt="The window to frame a wallpaper: a virtual screen with a portrait image on a blurred background and its controls" width="720">

#### Helpers

| Option | Effect |
|---|---|
| **Mirror** | Flips the image from left to right, in the wallpaper only. |
| **Rule of Thirds** | Shows lines that divide the screen into thirds, to help you place the subject. |
| **Snap** | On by default: as you drag the image, it snaps to the center and the edges of the screen, and a blue line shows where. |

The parts of the image outside the screen stay visible, but faded. When the image is enlarged past 100%, a notice over the screen warns that it will look blurry.

The full screen button, or <kbd>F11</kbd>, shows the virtual screen at its real size. A short notice reminds you that it is a simulation. Press <kbd>Esc</kbd> to come back.

#### Image and screens

| Option | Effect |
|---|---|
| **Darken** (under **Image**) | Darkens the whole wallpaper, up to 60%, so that icons and bars stay readable. |
| **Prepare For** | With several screens, chooses the one the wallpaper is made for. GNOME shows the same wallpaper on every screen and adapts it to the others. |
| **Desktop Simulation** | Draws an imitation of the bars of your desktop over the virtual screen. Turn it off to see the image alone. |

Like **Mirror**, **Darken** changes the wallpaper only, never the asset.

The simulation imitates GNOME, KDE Plasma, Cinnamon, Xfce, MATE, COSMIC or Budgie; the one you use is selected by default.

#### Empty space

Under **Empty Space**, choose what fills the screen around a smaller image.

| Choice | What it does |
|---|---|
| **Color** | Black by default. Pick one of the main colors of the image, or black or white. |
| **Gradient** | Starts from the two main colors of the image, from top to bottom. |
| **Blur** | A copy of the image, enlarged and blurred, behind the image itself. |
| **Mosaic** | The image repeated over the whole screen, handy for patterns. |

The rainbow swatch opens the GNOME color chooser.

A gradient has three more settings:

| Setting | Effect |
|---|---|
| **Angle** | Rotates the gradient (0° goes up, 90° to the right, 180° down). |
| **Start Color** and **End Color** | Open the GNOME color chooser. |
| **Swap Colors** | Exchanges the two colors. |

#### Set the wallpaper

**Set as Wallpaper** makes an image the size of the screen, so the desktop shows what you framed. A small window shows the preparation, then GNOME asks you to confirm.

Tick **Also Add the Edited Version to the Library** to keep that image as a new asset. It is added once the wallpaper is applied: if you cancel when GNOME asks you to confirm, nothing is added.

*See also: [Capturing and annotating](#capturing-and-annotating), [Your library](#your-library).* · [Back to contents](#contents)

## Capturing and annotating

Take a screenshot, paste an image or open one from your library, then annotate it with shapes, text, arrows, blur and more.

The editor opens inside the window of an open library, so there is always a place to keep the result.

> [!NOTE]
> Annotations never change the original file. They are kept next to it, and you can change them later.

<img src="../../data/screenshots/12.png" alt="The annotation editor on a screenshot, with a hand-drawn rectangle, an arrow, a text, a numbered step, a speech bubble and a blurred email address" width="720">

### Start a capture

An image to annotate (a screenshot, a pasted image or an image from your library) can be up to 8000 pixels on each side.

#### Take a screenshot

Choose **Take a Screenshot** in the import menu, press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd>, or use the **Take a Screenshot** action of the Pigoune icon (right-click it in your launcher).

Pigoune hides its window, and your desktop asks you to choose the area, a window or the whole screen.

Your desktop also saves its own copy of the screenshot, usually in **Pictures** or in its **Screenshots** folder. To avoid the duplicate, turn on **Preferences › Behavior › Keep Screenshots Only in Pigoune**: that copy is deleted for good, without going through the trash, once Pigoune has the screenshot. This only applies to the screenshots you take with Pigoune: those you take with your desktop or with another application are never touched. With the Flatpak, Pigoune first asks you to choose the folder where your desktop saves its screenshots, because it is not allowed to delete anything there without your permission.

Pigoune only deletes the very file your desktop has just saved for it, after checking its location, its date and its content. If anything is in doubt, the copy stays where it is and Pigoune tells you. Screenshots you take without Pigoune, and all your other files, are never touched.

When the copy stays, Pigoune tells you why:

- **It is in another folder**: Pigoune gives you its name so that you can choose it in Preferences.
- **The chosen folder is read-only for Pigoune**: choose it again in Preferences, without the read-only option of the folder chooser.
- **Your system does not say where the copy is**: this happens with the Flatpak on an older system, such as Ubuntu 24.04. The copy always stays there.
- **The disk does not allow a safe deletion**: some disks, often external ones, could not give the file back if a last check failed, so Pigoune does not touch it.
- **The copy could not be identified for certain**: for example, it has been changed since it was taken.

With this setting on, a screenshot you leave without saving it is not kept anywhere. If your computer stops at the very moment of the deletion, the copy may be found next to its usual place, in a folder named “Pigoune” followed by letters and digits.

#### Paste an image

Copy an image anywhere, then choose **Paste and Annotate** in the import menu or press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>V</kbd>.

#### Annotate an image of your library

Select the image and choose **Annotate…** in the details panel or the right-click menu, or press <kbd>Ctrl</kbd>+<kbd>E</kbd>. Animated images cannot be annotated.

#### Start from a desktop shortcut

Bind the command `pigoune --capture` (or the full Flatpak command below) to a key in the settings of your desktop:

```sh
flatpak run io.github.gor3pig.Pigoune --capture
```

If Pigoune is not running, it starts, reopens your last library and takes the screenshot.

### Annotate

The tools are in the editor panel, on the right (in a narrow window, in the panel that rises from the bottom). Each tool has a letter that selects it, shown in its tooltip.

| Tool | Key | What it does |
|---|---|---|
| Select | <kbd>V</kbd> | Select, move and resize an annotation |
| Crop | <kbd>C</kbd> | Keep only a part of the image |
| Rectangle, Ellipse | <kbd>R</kbd>, <kbd>O</kbd> | Shapes, filled or outline only; a rectangle can have rounded corners |
| Line, Arrow | <kbd>L</kbd>, <kbd>A</kbd> | A straight line, or an arrow that can be curved, with a choice of heads |
| Text | <kbd>T</kbd> | Add text: click, type, then click elsewhere or press <kbd>Esc</kbd> or <kbd>Ctrl</kbd>+<kbd>Enter</kbd> to finish. While you correct a text already there, <kbd>Esc</kbd> brings the old one back |
| Bubble | <kbd>U</kbd> | A comic speech or thought bubble with a movable tail and centered text |
| Steps | <kbd>N</kbd> | Numbered (or lettered) badges that renumber themselves. **Badge Number** starts at another number, for a tutorial over several images: the next badges follow |
| Pen, Highlighter | <kbd>P</kbd>, <kbd>H</kbd> | Smoothed freehand strokes |
| Blur, Pixelate | <kbd>B</kbd>, <kbd>X</kbd> | Hide private information: the effect applies to everything drawn below it. **Pixelate** can also cover it with a plain color |
| Spotlight | <kbd>S</kbd> | Dims everything but a rectangle, a rounded rectangle or an oval |
| Image | <kbd>I</kbd> | Places another image of your library, such as a logo or an icon, on this one |
| Backdrop | <kbd>D</kbd> | Surrounds the image with a background, a margin, rounded corners and a shadow |

<kbd>Delete</kbd> removes the selected annotation. To choose several with the **Select** tool, hold <kbd>Ctrl</kbd> and click each of them, in the image or in the layers, or press <kbd>Ctrl</kbd>+<kbd>A</kbd> to choose them all. Hidden and locked ones are left out. You can then move, duplicate, copy or delete them together, or give them the same color, and a single undo brings everything back. <kbd>Esc</kbd> lets them go.

**Crop** works with free or fixed proportions: draw the frame directly on the image, or pull its edges, then click **Apply** or press <kbd>Enter</kbd> to crop, **Cancel** or <kbd>Esc</kbd> to give up. Choosing another tool also drops a frame you have not applied, while saving, copying or exporting applies it. **Reset** goes back to the whole image: use it first to draw a new frame on an image that is already cropped.

#### Place an image

**Image** opens your library: choose a logo, an icon or any still image, and it appears in the middle, ready to be moved. Pull a corner to change its size, which always keeps its proportions, and the round handle to turn it. Its settings are the opacity, the rotation and the shadow, which are not kept for the next image you place. Transparent areas stay transparent.

Pigoune keeps a reduced copy with your annotations, so nothing changes if you later edit or delete the image you placed.

#### Settings of a tool

Every drawing tool keeps the last settings you used, from one image to the next, even after you close Pigoune: color (one of the eight, any other with the multicolored button, or one taken from the image with the eyedropper, which reads the backdrop too), opacity, thickness, shadow and more. A setting changed while an annotation is selected applies to that annotation, and the next one you draw with the same tool starts with it. The rotation, the curve of an arrow and the strength of a blur or a pixelation stay with their annotation, and a new image never starts with a weaker blur or pixelation than usual. On an image whose shorter side is over 1080 pixels, strokes, texts and step badges start larger so that they stay readable, as long as you have not chosen their size yourself. When a tool is chosen and no annotation is selected, **Reset** brings back its original settings. The text tool also has font, size, bold, italic, background, bubble and outline.

- **Line Type** chooses a solid, dashed or dotted stroke, for rectangles, ellipses, lines, bubbles, the pen and arrows with an even shaft.
- **Hand-Drawn Look** (Precise, Sketchy or Very Sketchy) gives rectangles, ellipses, lines, arrows and speech bubbles the look of a drawing made by hand. Rectangles, ellipses, lines and bubbles are drawn as if with a felt-tip pen: a stroke that swells and thins out, with a finer second one when the line is solid; an arrow only trembles slightly.
- The value of a slider is written next to its name, for example **Opacity 98%**.
- A shape keeps the same look every time you open it, and a copy looks exactly like the original.
- Arrows can be even or tapered. An arrow with a head at both ends is always even.
- A setting that would change nothing is not shown: for example, **Arrowhead Size** disappears when the arrow has no head.

#### Give the image a backdrop

A new image opens without a backdrop, and an image saved with one opens with it. Choose **Backdrop**, or click its row at the bottom of the **Layers** panel, to add one with the last settings you used, which Pigoune remembers even after you close it (except pictures: a background picture or a second capture stays with its image). The image is updated as you change them:

<img src="../../data/screenshots/17.png" alt="Two screenshots in window frames, fanned out on a blue and purple background, with an arrow going from one to the other, two numbered steps, a blurred email address and a caption in the margin" width="720">

- **Styles**: **Plain**, **Tutorial** and **Announcement** set everything at once. The **+** button saves the current settings under a name of your choice, up to 12 styles, and the cross next to it deletes the style. When the background follows the colors of the image, **Keep this background, whatever the colors of the image** saves it as it is. **Surprise Me** tries another look; **Undo** brings the previous one back.
- **Background**: **Matched** offers six gradients made from the colors of your image, **Image** uses a picture of your library, **Color** offers plain colors or a transparent background, and **Blur** uses your own image, enlarged and blurred, without the annotations you added to it. What you masked with **Blur** or **Pixelate** stays masked, but a filled shape is left out like the other annotations: if you used one to hide something, choose another background.
- **Frame** opens a menu of 33 frames with a preview of each: **Windows** (window, browser, code editor, video player…), **Devices** (laptop, tablet, phone, retro television, handheld console…), **Paper and Objects** (instant photo, notebook, cork board, chalkboard…) and **Effects** (glass, stack of cards, neon, comic…). A check marks the chosen one. The menu stays open while you try them; with the keyboard, the arrow keys move between frames and <kbd>Tab</kbd> closes the menu and goes to the next setting. The frame goes around the image and does not cover it; the tablet, the phone and the television only round its corners. The console puts its buttons at the sides of a wide image and below a tall one.
- **Margin**, **Rounded Corners** and **Shadow** follow the size of the image, so a small and a large screenshot get the same look. Some frames, such as the phone or the stamp, set the corners themselves: **Rounded Corners** is then grayed out.
- **Captures** shows a second image of your library with yours, **Side by Side** or as a **Fan**. It takes the shape of yours: what does not fit at the right or at the bottom is not shown. Everything behaves like one single image: annotations can go anywhere, straight on the screen, even over the slanted images of a fan. Only the **Crop** tool shows your image alone and flat, because it only cuts that one. On a very large image, **Captures** is grayed out.
- **Format** adds background around the image to make it square, 16:9 or a wide banner. The image itself is never cut.
- **Final Size** gives the size of the saved image, margin included.
- Annotations can go over the margin, the frame and the second capture: drag one there, or draw it there directly. Only what goes past the edge of the final image is cut. **Blur** and **Pixelate** go there too and hide everything below them, but only what they cover: check that nothing private is left beside them. On a transparent background, what they cover in the margin becomes white. **Spotlight** lights any place you choose and dims all the rest of the final image, background and frame included; empty places of a transparent background stay empty. An annotation left outside by a crop is cut at the edge of the image, until you move it by itself or onto the second capture.
- When you change the layout, the margin, the frame, the format or the crop, each annotation stays on the image below its center and leans with it in a fan. A line or an arrow keeps each end on its own image, and what you put on the second capture grows or shrinks with it. A caption on the frame or in the margin keeps its distance to the edge. You can still move, turn and set it freely, and a single **Undo** puts everything back. If the second capture leaves, its annotations stay where they are (a wider crop can then show them over your image) and return to their place with it, unless you moved them. A **Blur** and a **Pixelate** put on a picture added with the **Image** tool follow it, and what they hide entirely follows them. A **Blur** placed across both images follows the one below its center: check that it still covers the other one.
- The eye of the **Backdrop** row hides the backdrop without losing its settings, and **Remove the Backdrop** takes it away. Both can be undone.

With **Image** or a second capture, Pigoune keeps a reduced copy of the picture with your image, also in the backups: the result stays the same even if you delete that picture from the library.

You can still annotate, crop or move an annotation: click it on the image to go back to the **Select** tool.

#### Speech bubbles

- Drag to draw the bubble, then type: the text is centered and wraps by itself. Double-click a bubble to edit its text.
- **Bubble Shape** chooses an oval, a rounded rectangle or a cloud for a thought, and **Cloud Bumps** sets the size of the cloud’s bumps.
- Drag the round handle at the tip of the tail to aim it anywhere. The tip can go as far as one bubble width to the side, or one bubble height above or below the bubble.
- **Bubble Lettering** chooses a comic font or the normal font, and **Bubble Fill** the color inside.
- Turn on **Shadow** and pick a soft or a hard one with **Shadow Style**. A dashed **Line Type** makes a whisper.

#### Draw precisely

- Hold <kbd>Shift</kbd> while drawing for straight lines at multiples of 45 degrees, and for perfect squares or circles.
- Hold <kbd>Shift</kbd> before starting a **Pen** or **Highlighter** stroke to draw it perfectly straight.
- Hold <kbd>Shift</kbd> while moving an annotation to keep it on one line, or while pulling a corner to keep its proportions.
- Hold <kbd>Alt</kbd> while moving to switch off the guides that align an annotation with the image, with the backdrop and with the other annotations.
- <kbd>+</kbd> and <kbd>-</kbd> zoom, <kbd>0</kbd> fits the image to the window and <kbd>1</kbd> shows it at its actual size, as in the preview. The mouse wheel zooms too, and dragging with the middle button moves a zoomed image whatever the tool.
- Undo and redo work as everywhere: <kbd>Ctrl</kbd>+<kbd>Z</kbd> and <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd>.

#### Select and edit

A new annotation stays selected: you can move it, resize it by its handles and change its settings right away. Pigoune goes back to the **Select** tool after each drawing. To draw several in a row, double-click the drawing tool or press its letter twice.

- A drawing tool always draws, even on top of another annotation. To select an annotation, use the **Select** tool, or hold <kbd>Ctrl</kbd> with a drawing tool.
- An empty shape is selected by its outline. Once it is selected, you can also drag it by its inside.
- A selected arrow has a round handle in the middle: drag it to bend the arrow, double-click it to straighten the arrow.
- A selected bubble has a round handle at the tip of its tail.
- To move a blur, a pixelation or a spotlight, drag it by its inside with the **Select** tool.
- The arrow keys nudge the selection by one pixel (ten with <kbd>Shift</kbd>).
- <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd> duplicates it.
- <kbd>Ctrl</kbd>+<kbd>C</kbd> copies it and <kbd>Ctrl</kbd>+<kbd>V</kbd> pastes it, even on another image.

#### Resize and turn

- A selected **text** has handles like the other annotations: dragging one scales the letters, and the opposite corner stays where it is.
- The round handle above the frame of a selected annotation **turns** it. Hold <kbd>Shift</kbd> to turn in steps of 15 degrees. A step badge or a spotlight does not turn.
- A rectangle, an ellipse, a bubble, a text, an image, a blur and a pixelation also have a **Rotation** setting in the panel, from -180 to 180 degrees, for an exact angle.
- A line, an arrow, a pen stroke or a highlighter stroke turns around the center of its frame, and has no angle setting.
- The frame and the handles turn with the annotation, and a click selects it where you see it.

### Layers

Every annotation is a layer. The **Layers** panel lists them from front to back.

<img src="../../data/screenshots/13.png" alt="The editor in dark style with a speech bubble selected, its settings under Properties, and the Layers panel listing the annotations" width="720">

| To… | Do this |
|---|---|
| **Change the order** | Use the buttons above the list, or drag a row by its grip or its name. |
| **Hide or show** | Click the eye of a row. |
| **Lock** | Click the padlock, so it cannot be moved by mistake. |
| **Rename** | Double-click the name, click it again after a pause on the selected layer, or right-click the row. |
| **Duplicate, delete** | Use the buttons above the list, or right-click a row. |

<kbd>Ctrl</kbd>+<kbd>]</kbd> and <kbd>Ctrl</kbd>+<kbd>[</kbd> change the order too. Add <kbd>Shift</kbd> to send the layer all the way to the front or to the back. All these actions are also in the right-click menu, on a row or on an annotation of the image. On a row, a long press or the <kbd>Menu</kbd> key opens the same menu.

A hidden layer disappears from the editor and from the result, but it is not deleted: you can show it again at any time.

### Your workspace

**Tools**, **Properties** and **Layers** share the panel on the right, one under the other. In a narrow window, this panel opens from the bottom, and **Properties** and **Layers** become two tabs. The tools are a small grid of icons: hover over one to see its name and its shortcut. Drag the handle between **Properties** and **Layers** to make one of them taller: Pigoune remembers it.

The button next to **Redo** in the header, or <kbd>F9</kbd>, hides the whole editor panel to give the image more room. **Save** and the copy, export and capture buttons then move to the header.

Pigoune remembers whether the panel is hidden. None of this changes your annotations, the selected tool or the zoom.

### Hide what is private

A **Blur** or a **Pixelate** annotation hides what is under it, annotations included. Like every annotation, it never destroys anything: the original file stays as it was imported. It is saved with the other annotations and stays editable: you can move it, resize it or hide it later. Its starting strength follows the size of the image, so that it hides as much on a large photo as on a small one; increase it if you can still guess what is under it.

> [!WARNING]
> The original image stays in your library, including what you hid. A blur or a pixelation is not a guarantee: with the right tools, digits or a short text can sometimes be worked out from what is left, above all when the setting is light and the text is large. For a password or a card number, choose **Pixelate** and set **Cover With** to **Plain Color**: nothing is left to find under it. Never share the original file.

Pigoune takes this into account:

- If a blur or a pixelation is hidden (with the eye of its layer), some information may be visible again in the result. Pigoune warns you before you **copy** or **export** such an image, **open it with another application**, set it as your **wallpaper**, use it in the **backdrop** of another image or place it on one. For the image you are editing, it also offers to show the hidden effect first.
- Dragging such an image out of Pigoune is refused until you show the hidden effects again, with no option to continue anyway.
- Exporting a collection or the whole library gives every original **and** a copy of each annotated image, so the originals may contain things that are no longer visible on the annotated copies. Pigoune reminds you of this and asks you to confirm before it exports: the originals cannot be left out.
- What you remove with **Crop** is not erased either: it stays in the original, and a new crop can bring it back. Share a copy or an export, never the original.
- The **backdrop** of an image can show another one, and the **Image** tool places another one on it. Both keep a copy of that picture as it was when you chose it: if you blur something on it later, the copy still shows it without the blur. Choose the picture again to bring it up to date.
- **Show in Files** does not ask this question: it reveals a copy of the annotated image in your file manager, where it can then be opened or copied. Check the hidden effects first if that matters.

### Keep the result

- **Save** adds the annotated image to your library under a name based on the date, with the `capture` tag, and shows it selected. If a collection is open, the capture goes into it and the message names it. An image that is already in the library is refused, and the message names the existing asset.
- The menu next to **Save** copies the annotated image to the clipboard (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>C</kbd>) or exports it as a PNG (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>E</kbd>). The name offered for the PNG is that of the asset followed by “(annotated)”, so the export never takes the name of your original. A capture that is not saved yet is named after its date and time.
- If you go back without saving, Pigoune asks what to do first: save, discard or stay in the editor. It also asks when nothing was drawn on the capture.
- If Pigoune closes while you annotate a capture, the capture is kept as a draft, and Pigoune offers to resume it the next time a library opens. Unsaved annotations on an image of your library are kept apart in the same way if Pigoune stops unexpectedly: it offers them the next time you open the library or annotate that image, and the library itself does not change until you save.

#### Reopen the annotations later

Select an annotated asset and choose **Annotate…** (in the details panel or the right-click menu). Saving updates the same asset. **Show Original** opens your file manager on the untouched image stored in the library.

The grid, the preview and the **Duplicates** tab show the annotated image, but the search for duplicates compares the originals. Copying or exporting the annotated image gives a PNG with the annotations merged into it. The original stays next to the annotated image: it follows the annotated image to the trash and back, and counts toward the space your library takes up.

### Compare with the original

In the detailed preview, an annotated image shows an eye button at the bottom right. **Hold** it down to see the original image, and release it: the annotated image comes back at once.

It is a momentary view, not a switch, so nothing stays on screen by mistake: the annotated image also comes back if you switch to another image, close the preview or leave the window.

Nothing is changed or saved. The button is dimmed if the original file is not available.

*See also: [Reusing assets](#reusing-assets), [Keyboard shortcuts](#keyboard-shortcuts).* · [Back to contents](#contents)

## Trash and undo

Nothing is lost until you empty the trash, and most changes can be undone.

### The trash

Press <kbd>Delete</kbd>, or choose **Move to Trash** in the right-click menu, to send assets to the trash.

Open **Trash** at the bottom of the sidebar to restore assets, with **Restore** in the right-click menu or in the details panel, or to empty it for good.

Assets in the trash can still be copied, exported or opened with another application, but not changed.

### Undo and redo

| To… | Do this |
|---|---|
| **Undo** | Press <kbd>Ctrl</kbd>+<kbd>Z</kbd>, click **Undo** at the top of the sidebar, or click **Undo** in the message that appears after an action. |
| **Redo** | Press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd> (or <kbd>Ctrl</kbd>+<kbd>Y</kbd>), or click **Redo** next to **Undo** or in the message that follows an undo. |

You can redo a change that was undone until you make another change.

#### What can be undone

- Changes to assets: moving them to the trash or to a collection, renaming them, and changing their tags, favorites, notes and credits.
- Creating, renaming, customizing, moving or deleting a collection, and moving assets in its custom order.
- Creating, editing, reordering or deleting a smart collection.

#### Good to know

- Imports cannot be undone. Emptying the trash, or removing a missing asset from the library in the **Health** tab, clears the undo history.
- The history keeps the last 100 changes, until the library is closed.
- If an import takes an asset out of the trash, the earlier move of that asset to the trash is no longer in the undo history.
- Creating a collection can only be undone while the collection is still empty. Once it contains assets, use **Delete…** instead. A collection created from **Add to a Collection…** is an exception: **Undo** removes it together with the filing of the assets it received.
- When an undo is no longer possible, Pigoune says so and leaves that change as it is. The next <kbd>Ctrl</kbd>+<kbd>Z</kbd> undoes the change before it. If the undo only failed for a passing reason, such as a full disk, the change stays in the history and you can try again.
- A message that follows an action counts only what really changed: assets that were already in the collection or already had the tag are not counted.

*See also: [Organizing](#organizing), [Your library](#your-library).* · [Back to contents](#contents)

## Your library

A library is a regular folder whose name ends with `.pigoune`. Everything Pigoune keeps for you lives inside it.

### What is inside

- `files/`: a copy of every asset, with its original file name, sorted into small subfolders so that even very large libraries stay easy to handle.
- `library.db`: the database holding collections, tags and all other information.
- `cache/`: the thumbnails and the analysis data of the images, which Pigoune can rebuild at any time.

### Move a library

Because everything is inside this folder, a library is **portable**: copy it to an external drive or to another computer and open it there with Pigoune. Close Pigoune before you copy the folder.

A library can only be open in one Pigoune window at a time. If you keep a library in a synced folder (Nextcloud, Syncthing…), close Pigoune on one computer before opening it on another.

> [!NOTE]
> A library that has been opened and upgraded with a newer Pigoune can no longer be opened with an older one. For example, a library opened with Pigoune 4.5 is refused by Pigoune 4.4 and older. **Manage Library** shows which versions can open it. Make a backup before you update if you may want to go back.

### Back up and restore

A backup puts the whole library in a single ZIP archive: the assets, their collections, tags, notes and dates, and the trash if you wish. It does not hold the thumbnails, which Pigoune rebuilds. Any file manager can open the archive.

The archive holds the original images: what you hid with an annotation can be read in it.

**Back up**: choose **Back Up Library…** in the main menu.

1. Choose the folder to **Save In**. The archive is named after the library and the day, such as `Logos 2026-12-20.zip`, and never replaces an existing file.
2. Turn **Include the Trash** on to keep the assets in the trash too (it is off at first).
3. Leave **Verify the Archive After It Is Created** on to have Pigoune read the archive again and make sure it is intact. It takes a little longer.
4. Click **Back Up**. A bar shows the progress, and you can cancel. The last page gives the number of files and the size, and **Show in Files** opens the folder. It also says how many assets have no readable file and are not in the archive, if there are any: see [Check the health of your library](#check-the-health-of-your-library).

**Last Backup** gives the date of the last backup of this library made on this computer.

Pigoune does not quit while a backup or a restoration is running: wait for it to finish or cancel it first.

**Restore**: choose **Restore a Backup…** in the main menu. It works even when no library is open.

1. Choose the **Backup** file (a ZIP archive made by Pigoune) and the folder to **Restore In**.
2. Click **Restore**. Pigoune checks the archive as it copies it, and creates no library if the archive is damaged.
3. **Open the Library** opens the restored library.

Restoring always creates a **new** library next to your others, named like the original (with `(2)` added if that name is taken). It never replaces an existing library. Pigoune refuses a file that is not a backup, a damaged archive, and a backup made by a newer version than yours.

### Manage Library

Choose **Manage Library** in the main menu to see what the open library holds and to look after it. The window has six tabs.

| Tab | What it is for |
|---|---|
| **Overview** | See the numbers and records of the library |
| **Content** | See the share of each format and color |
| **Storage** | See how much space the library takes up on your disk |
| **Health** | Check the files against the database |
| **Duplicates** | Find assets that look alike |
| **Export** | Copy every asset into folders |

<img src="../../data/screenshots/05.png" alt="The Overview tab of Manage Library in dark style, with the number of assets, collections, tags and favorites, and the records" width="720">

#### Overview

The name and location of the library, the number of assets, collections, tags and favorites, and the **Records**: the heaviest, the largest, the newest and the oldest asset. Click one to see it in the grid.

#### Content

A ring chart shows how the space is divided between formats, by size or by number of assets. The tab also shows the number of animated images, SVG images and assets in the trash, and the detected colors with the number of assets where each one is a main color.

#### Storage

A single bar shows how much space the library takes up on its disk, split between the assets, the thumbnails, the database and the trash, next to the other files and the free space.

Below are the location of the library (with buttons to copy it or open its folder), whether that disk is removable, the space taken by the thumbnails, when the library was created and which versions of Pigoune can open it.

**Clear** next to the thumbnails frees their space. Pigoune makes them again quietly in the background, while you are not using it.

**Read Again…** next to **Text in Images** reads the text of every image from scratch. You rarely need it, because Pigoune already reads your images again when you change the languages. It is useful if the text of some images seems wrong or missing. Your files, tags and notes are not touched, and the text already found can still be searched while the reading goes on. This line only appears when **Search the Text in Images** is turned on.

### Check the health of your library

The **Health** tab compares the files on the disk with the library’s database.

<img src="../../data/screenshots/11.png" alt="The Health tab listing a missing file, a damaged file and an unregistered file, each with its buttons" width="720">

**Check** reads every file, except those in the trash, and lists:

- the **missing** files;
- the **damaged** files, whose content no longer matches what was imported;
- the **unregistered** files, which are in the library folder but unknown to the database.

The check runs in the background and can be canceled. It never changes or deletes anything by itself. Assets that are in the trash are not reported: their files are deleted when the trash is emptied, and if you restore an asset, the next check looks at it again.

#### Fix a problem

- **Add** (or **Add All**) puts an unregistered file back in the library, in **Unclassified**, without moving the file. **Add** explains why when a file cannot be added, for example when it is not an image; **Add All** only gives the number of these files.
- **Replace…** lets you choose an intact copy of a missing or damaged file. Pigoune accepts it only if its content is identical to what was imported, then puts it into the library and keeps the asset’s name, tags and collections.
- **Remove…**, then **Remove from the Library**, removes a missing asset when no copy is left, after a confirmation that says it cannot be undone. This is never offered for a damaged file, since the file still exists.
- **Move to Trash** is offered for a damaged file instead. You can undo it from the message that appears.

### Find duplicates

The **Duplicates** tab groups the assets that look alike, such as the same logo as a PNG and an SVG, or in two sizes.

Pigoune analyzes the image of every asset quietly in the background. It works more slowly while you are using it, so that everything stays smooth, and very large images wait until you stop for a moment. When you close Pigoune, it keeps what it has already found and goes on from there the next time. A small progress bar above **Trash**, in the sidebar, and the **Overview** tab show its progress. The **Duplicates** tab says how many assets are still waiting.

#### Run the search

Click **Search**. Pigoune first analyzes the assets that could be duplicates in detail (only once), then compares them. A progress bar shows how far it is, and **Cancel** stops the search. It lists the groups; in each one, the largest image comes first.

- A group shows its first six assets. **Show N More** adds twenty at a time, and the thumbnails load as you scroll.
- Pigoune shows the first twenty groups. If there are more, deal with those, then search again.
- Each group is only a suggestion: the assets look alike, which does not make them identical.
- Pigoune compares the images in two steps, then marks each asset **Identical** or **Probable** against the asset to keep. A group only holds assets that all look alike, and holds 40 assets at most.

#### Clean up a group

1. Pick the asset to keep with its round button. The largest image is picked first, and this choice deletes nothing.
2. Tick the **Move to Trash** box on each asset you want to remove. Nothing is ticked for you.
3. Click **Move N Assets to the Trash…**, which appears once something is ticked. A summary shows what is kept and what goes to the trash, with the collections, tags and notes that go with it: the asset you keep does not get them.
4. Confirm. Only the assets you ticked are moved, and **Cancel** changes nothing.

A message lets you undo the move: the assets stay in the trash until you empty it, or for 30 days if it empties itself.

If the assets changed since the search, Pigoune moves nothing and searches again.

Choosing a row shows that asset in **All**.

#### Ignore look-alikes that are not duplicates

- **Ignore Group** in the **⋮** menu of a group, or **Not a Duplicate** in the **⋮** menu of one row, stops Pigoune from offering those assets as duplicates of each other. The message lets you undo it.
- **Ignored (N)**, at the top of the tab, lists what you ignored. Each entry is either a group or a single asset with the assets it is kept apart from.
- **Stop Ignoring** removes a single entry from this list, and **Show All Again…** all of them.

The **Ignored** button stays there when you reopen **Manage Library**, and **Undo** (<kbd>Ctrl</kbd>+<kbd>Z</kbd>) updates the list.

<details>
<summary>How ignoring works</summary>

Ignoring a group only affects the assets of that group. They are no longer offered with each other or with the other assets that look like them. Those other assets are still offered in their own groups. A new image that looks like one of them is still offered with that one.

</details>

#### Leave a collection out

- Right-click a collection in the sidebar and choose **Leave Out of Duplicate Search**, then confirm. Its sub-collections follow.
- The **Left Out** button of the **Duplicates** tab lists the collections left out, with where each one sits and how many sub-collections go with it. **Include** puts a collection back, and **Undo** works too.
- **Include in Duplicate Search** in the right-click menu does the same from the sidebar. For a sub-collection left out through its parent, the menu names that parent.
- An asset is left out only when **every** collection it belongs to is left out. An asset in no collection, or in another one, is still compared.
- The **Duplicates** tab also says how many collections are left out. This does not affect **Find Similar…** or the duplicates detected during an import.

### Export the whole library

The **Export** tab copies every asset into a folder you choose.

- Pigoune creates a folder named after the library, with one subfolder for each collection and sub-collection, and puts the original files inside. The tab shows an example made from your own library.
- Assets that belong to no collection go into an **Unclassified** folder. An asset that belongs to several collections is copied into each of them. Assets in the trash are left out.
- An annotated image is exported as its original **and** a copy of the annotated image. See [Hide what is private](#hide-what-is-private).
- Nothing is ever overwritten: if a folder with that name already exists, the export is created as `Name (2)`. The button is disabled when the library is empty.
- A window shows how many files are done and has a **Cancel** button. If you cancel, the files already copied stay in the folder.
- When at least one image has an author, a license or a source, Pigoune offers **Add a Credits Table**, off at first. It adds a `Credits.csv` file, which a spreadsheet can open, with the file, name, author, license and source of each image. Your notes are never in it. The export of a single collection offers the same.

> [!NOTE]
> Tags, notes and favorites stay in Pigoune, so this is not a full backup. For that, use **Back Up Library…** (see [Back up and restore](#back-up-and-restore)).

*See also: [Preferences](#preferences), [Reusing assets](#reusing-assets).* · [Back to contents](#contents)

## Preferences

Open **Preferences** from the main menu, or press <kbd>Ctrl</kbd>+<kbd>,</kbd>. The settings are split into four pages. The magnifier at the top finds a setting by its name.

### General

| Setting | What it does |
|---|---|
| **Interface Language** | Pigoune follows the language of your system unless you choose another one. The change applies at the next start; **Restart** applies it at once. A few windows provided by GNOME, such as the one to choose a folder, may stay in the language of the system. |
| **Reopen the Last Library** | At startup, opens the library you left open. Turn it off to start from the welcome page. |
| **Recent Libraries** | How many recent libraries the main menu and the welcome page offer, from 0 to 8. Choose 0 to turn the list off. |
| **Reopen the Last Entry** | A library opens on the sidebar entry you used last (a collection or a tag, for example) instead of **All**. |
| **Show What’s New After an Update** | A small window lists the main changes the first time a new version starts. The **About** window keeps those of the current version. |
| **Confirm Before Emptying the Trash** | Asks you to confirm before the trash is emptied. |
| **Empty the Trash Automatically** | Assets are deleted for good after 30 days in the trash. Off by default. |

### Display

#### Grid options

| Setting | What it does |
|---|---|
| **Show Asset Names** | Shows the name under each thumbnail. When names are hidden, hover over a thumbnail to see its name. |
| **Clickable Asset Names** | The name reacts to clicks, double-clicks and drags like the thumbnail. Turn it off and the name counts as empty space. Shown only when names are shown. |
| **Show Formats** | A badge shows the format of each asset (SVG, PNG…) on its thumbnail. |
| **Thumbnail Background** | The default background, white, gray, black or a checkerboard, to see white or black images and transparent areas. |
| **Play Animations on Hover** | Turn it off if moving thumbnails distract you. Animations still play in the details panel and the preview. |

When names are not clickable, only the thumbnail reacts to clicks, double-clicks and drags, and a selection rectangle can start from the name.

#### List options

| Setting | What it does |
|---|---|
| **Row Density** | The height of the rows of the list: **Compact**, **Standard** or **Comfortable**. It applies at once. |
| **Show the List Footer** | A line under the list gives the number and size of the assets shown and selected. |

#### Thumbnail size

| Setting | What it does |
|---|---|
| **In the List** | The size of the thumbnail of each row: Small, Medium or Large. |
| **In the Mosaic** | The height of the rows of thumbnails: Small, Medium or Large. |

#### Mosaic options

| Setting | What it does |
|---|---|
| **Spacing** | The space between the thumbnails: **Tight**, **Normal** or **Spacious**. It applies at once. |

#### Sidebar options

| Setting | What it does |
|---|---|
| **Show Asset Counts** | Shows a count next to each entry. While you search or filter, only matching assets are counted. |
| **Show Tags** | Turn it off to hide the tags section. Tags still appear in the details panel, and searches still find them. |
| **Show Smart Collections** | Turn it off to hide that section. Your smart collections are kept and come back when you turn it on again. |

Tags with no matching asset are dimmed while you search or filter.

### Behavior

| Setting | What it does |
|---|---|
| **Open Assets on Double-Click** | A double-click opens the asset in its default application instead of the preview. <kbd>Space</kbd> still opens the preview. |
| **Search the Whole Library** | Searches and filters look everywhere, not only in the selected entry, except in the trash and in smart collections. |
| **Search the Text in Images** | Finds images by the text they contain. See [Text in images](#text-in-images). Turning it off erases the text already read. |
| **Languages to Read** | The languages of the text in your images. Shown when the setting above is on. |
| **Keep Screenshots Only in Pigoune** | Deletes the copy your desktop saves of a screenshot taken with Pigoune. See [Take a screenshot](#take-a-screenshot). Off by default. |
| **Your Desktop’s Screenshots Folder** | The folder where your desktop saves its screenshots. Shown in the Flatpak when the setting above is on. |

**Search the Whole Library** is on by default, and the label in the search field changes it at any time.

### Shortcuts

Most of the shortcuts listed in [Keyboard shortcuts](#keyboard-shortcuts) can be changed here. Select an action, then press the new key combination.

- Pigoune refuses a combination already used by another action, and tells you which one.
- It also refuses a single letter, because typing in the grid starts a search. Use <kbd>Ctrl</kbd> or <kbd>Alt</kbd> with a key, or a function key.
- It refuses the keys it keeps for itself, such as <kbd>F2</kbd>, <kbd>F10</kbd> and <kbd>F11</kbd>.
- A button next to a changed shortcut brings back its default, and **Restore All Shortcuts** brings back all of them.
- The standard shortcuts (copy, paste, select all, undo, redo and quit) are shown with a lock and cannot be changed.
- Some actions, such as importing a folder, exporting or restoring assets, have no shortcut until you give them one.

### Style and colors

The three round buttons at the top of the main menu choose the style: **Follow the System** (the default), **Light Theme** or **Dark Theme**. The choice applies at once and is remembered. The welcome page has them too.

The accent color is not set in Preferences: Pigoune follows the one you choose in GNOME **Settings**, under **Appearance**. It colors selections, switches and highlights.

*See also: [Keyboard shortcuts](#keyboard-shortcuts), [Your library](#your-library).* · [Back to contents](#contents)

## Keyboard shortcuts

Press <kbd>Ctrl</kbd>+<kbd>?</kbd> to see the shortcuts of Pigoune. Most of them can be changed in **Preferences**, on the **Shortcuts** page. The keys of the preview are also described in [The detailed preview](#the-detailed-preview).

### Libraries and import

| Action | Shortcut |
|---|---|
| New library | <kbd>Ctrl</kbd>+<kbd>N</kbd> |
| Open a library | <kbd>Ctrl</kbd>+<kbd>O</kbd> |
| Import files | <kbd>Ctrl</kbd>+<kbd>I</kbd> |
| Paste files or an image to import | <kbd>Ctrl</kbd>+<kbd>V</kbd> |

### Browsing

| Action | Shortcut |
|---|---|
| Search | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| From the search field, go to the first result | <kbd>Enter</kbd> |
| Go to a collection or a tag | <kbd>Ctrl</kbd>+<kbd>G</kbd> |
| Detailed preview | <kbd>Space</kbd> or <kbd>Enter</kbd> |
| Select all / deselect all | <kbd>Ctrl</kbd>+<kbd>A</kbd> / <kbd>Esc</kbd> |
| Copy | <kbd>Ctrl</kbd>+<kbd>C</kbd> |
| Larger / smaller thumbnails | <kbd>Ctrl</kbd>+<kbd>+</kbd> / <kbd>Ctrl</kbd>+<kbd>-</kbd>, or <kbd>Ctrl</kbd>+mouse wheel |
| Grid / mosaic / list | <kbd>Ctrl</kbd>+<kbd>1</kbd> / <kbd>Ctrl</kbd>+<kbd>2</kbd> / <kbd>Ctrl</kbd>+<kbd>3</kbd> |
| Context menu | <kbd>Menu</kbd> or <kbd>Shift</kbd>+<kbd>F10</kbd> |

### Organizing assets

| Action | Shortcut |
|---|---|
| Rename the selected asset (or all the selected assets) | <kbd>F2</kbd> |
| Add to or remove from favorites | <kbd>Ctrl</kbd>+<kbd>D</kbd> |
| Add a tag | <kbd>Ctrl</kbd>+<kbd>T</kbd> |
| Add to a collection | <kbd>Ctrl</kbd>+<kbd>K</kbd> |
| Move to a collection (from **All**, **Unclassified** or a collection) | <kbd>Ctrl</kbd>+<kbd>M</kbd> |
| Move earlier or later in a custom order | <kbd>Alt</kbd>+<kbd>←</kbd> or <kbd>Alt</kbd>+<kbd>→</kbd> |
| Move to trash | <kbd>Delete</kbd> |

### Sidebar

| Action | Shortcut |
|---|---|
| Rename or edit the selected entry | <kbd>F2</kbd> |
| Delete the selected collection, smart collection or tag | <kbd>Delete</kbd> |
| Move between the entries | <kbd>Up</kbd> / <kbd>Down</kbd> |
| Move between the tags | The four arrows, <kbd>Home</kbd> / <kbd>End</kbd> |
| Expand or collapse an entry | <kbd>Right</kbd> / <kbd>Left</kbd> |

### Annotating

| Action | Shortcut |
|---|---|
| Take a screenshot to annotate | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd> |
| Paste an image to annotate | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>V</kbd> |
| Annotate the selected image | <kbd>Ctrl</kbd>+<kbd>E</kbd> |
| Copy the annotated image | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>C</kbd> |
| Export the annotated image | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>E</kbd> |
| Edit the selected text | <kbd>Enter</kbd> or <kbd>F2</kbd> |
| Select several annotations | <kbd>Ctrl</kbd>+click |
| Select all annotations | <kbd>Ctrl</kbd>+<kbd>A</kbd> |
| Copy the selected annotation, then paste it, even on another image | <kbd>Ctrl</kbd>+<kbd>C</kbd>, <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Duplicate the selected annotation | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd> |
| Delete the selected annotation | <kbd>Delete</kbd> or <kbd>Backspace</kbd> |
| Bring forward, send backward | <kbd>Ctrl</kbd>+<kbd>]</kbd> / <kbd>Ctrl</kbd>+<kbd>[</kbd> |
| Bring to front, send to back | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>]</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>[</kbd> |
| Rename the layer selected in the list | <kbd>F2</kbd> |
| Move the selected annotation | Arrow keys |
| Zoom in, zoom out | <kbd>+</kbd> / <kbd>-</kbd> |
| Fit to window, actual size | <kbd>0</kbd> / <kbd>1</kbd> |
| Show or hide the editor panel | <kbd>F9</kbd> |

The letters of the tools are in the same window, and described in [Annotate](#annotate).

### Everywhere

| Action | Shortcut |
|---|---|
| Undo | <kbd>Ctrl</kbd>+<kbd>Z</kbd> |
| Redo | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd> or <kbd>Ctrl</kbd>+<kbd>Y</kbd> |
| Help | <kbd>F1</kbd> |
| Preferences | <kbd>Ctrl</kbd>+<kbd>,</kbd> |
| Close the window | <kbd>Ctrl</kbd>+<kbd>W</kbd> |
| Quit | <kbd>Ctrl</kbd>+<kbd>Q</kbd> |

*See also: [Preferences](#preferences).* · [Back to contents](#contents)

## Questions and answers

### Can I delete my original files after importing them?

Yes. Pigoune works on its own copies, stored inside the library.

### Does annotating an image change my original?

No. Annotations, blur and pixelation included, are kept next to the original, which stays exactly as it was imported. See [Hide what is private](#hide-what-is-private) before sharing an annotated image.

### Does Pigoune send anything over the internet?

No. Pigoune works fully offline, with no account and no telemetry. Checking for updates is never done by Pigoune itself: Flatpak, your package manager or an AppImage manager does it, and only asks the Pigoune repository or the GitHub releases whether a new version exists.

### How do I update Pigoune?

The Software app takes care of it: it offers each new version, and installs it by itself when automatic updates are turned on. `flatpak update` installs it too.

If Pigoune stays open, a banner at the top of the window also tells you about the new version within half an hour. Click **Update**, wait for the installation, then click **Restart**.

This describes the Flatpak version, the recommended one. If you installed the RPM or DEB package from the Pigoune repository, your system updates it with the rest: `sudo dnf upgrade` (or `sudo zypper update`) and `sudo apt upgrade`. If you installed one of these packages from a downloaded file, download the next one and install it the same way. The AppImage can be updated with an AppImage manager such as AppImageUpdate or AppManager. The installation commands are in the [README](https://github.com/Gor3pig/Pigoune#installation).

### Can I go back to an older version of Pigoune after updating?

Yes, but only with a copy of your library made before the update. Some versions upgrade the library to a new format the first time they open it, and older versions can no longer open it. Pigoune 4.5 does so, to keep the order you give to your collections: Pigoune 4.4 and older refuse a library opened with it, and a backup made with it.

Before you update, close Pigoune and copy the library folder. To go back, open that copy with the older version.

### Why does Pigoune offer to repair my library?

Pigoune was interrupted while it was writing, by a power cut for example. Make sure that the library is not open in another application, such as a second version of Pigoune, then click **Repair and Open**. Pigoune undoes the unfinished change only: everything saved before it is kept. The button becomes available after three seconds.

The Flatpak version asks this question for a library kept outside its private folder. In the other cases, the repair happens by itself.

### Why does Pigoune say a file is unreadable?

The file is damaged, or is not really in the format its name suggests. Pigoune checks the content of each image, not just its extension.

### I imported the same file twice. Where is the second copy?

There is none. Pigoune recognizes duplicates and adds the existing asset to the target collection instead.

### How do I report a bug or suggest an idea?

Open an issue on [GitHub](https://github.com/Gor3pig/Pigoune/issues).

*See also: [Getting started](#getting-started).* · [Back to contents](#contents)
