# Pigoune architecture

This document gives a map of the code base: where things live, how they fit together and
which choices shape them. It describes the current state; the code is the final reference.

## Technology

| Area | Choice |
|---|---|
| Language | Rust (edition 2024), `unsafe` forbidden |
| User interface | GTK 4 and libadwaita through `gtk4-rs` and `libadwaita-rs`, layouts written in Blueprint |
| Image decoding | glycin, which decodes images in a sandbox (SVG, raster formats including AVIF, HEIC, JPEG XL and TIFF, animated GIF, ICO); PSD (from its merged image) and GIMP files are read by Pigoune itself (`media/psd.rs`, `media/xcf.rs`), and PDF, EPS and Illustrator files are drawn by Ghostscript |
| Data | SQLite through `rusqlite` (bundled), the single source of truth of a library |
| File fingerprints | BLAKE3 |
| Identifiers | UUID v7, ordered by creation time |
| Application settings | GSettings (`data/io.github.gor3pig.Pigoune.gschema.xml`) |
| Translations | gettext, with American English as the source language |
| Build | Cargo, driven by Meson for installation, packaged with Flatpak on the GNOME 51 runtime, and as an RPM (`packaging/pigoune.spec`), a DEB (`packaging/build-deb.sh`) and an AppImage (`packaging/build-appimage.sh`) |

## Two crates

```
crates/
├── pigoune-core/   The library logic. No dependency on GTK.
└── pigoune-app/    The GNOME application: windows, widgets, thumbnails, drag and drop.
```

### `pigoune-core`

Everything that touches a library lives here: creating and opening libraries, the database
schema and its migrations, importing files and folders, duplicates, collections, smart
collections, tags, favorites, metadata, search and filters, the trash, export, undo, batch
renaming (`batch_rename.rs`) and backup and restoration (`backup.rs`, `backup_io.rs`,
`backup_restore.rs`).

- **Commands and undo.** Every change goes through a command (`AssetCommand`,
  `CollectionCommand`, `TagCommand`, `SmartCollectionCommand`). Applying a command returns its exact inverse, which the
  history keeps to undo it later. This is what makes <kbd>Ctrl</kbd>+<kbd>Z</kbd> reliable. A
  change that could not be undone because of the drive stays in the history, to be tried again.
- **All or nothing.** Each command runs in a SQLite transaction, so a failure never leaves a
  library half changed.
- **Explicit errors.** Errors are typed (`LibraryError`, `ImportError`, `CollectionError`, ...)
  so that the application can turn each of them into a clear message.
- **Smart collections** are saved searches over the whole library or one collection, the trash left
  aside: an `AssetFilter` (words and every filter), and the collection to look in if any. Their
  content is computed when they are shown, so new imports appear by themselves. `AssetView::Smart` lets the rest of the code treat them like any other view.
- **Tests** live in `crates/pigoune-core/tests/` and work on real temporary libraries, with
  sample images in `tests/fixtures/`. `random_undo.rs` plays seeded random sequences of changes
  (trash, favorites, renames, collections, tags, smart collections) and checks that undoing them
  all brings the library back to its exact starting state; when it fails, the message gives the
  seed to replay. `exotic_imports.rs`, `export_edge_cases.rs` and `library_failures.rs` cover
  odd files, odd names and broken libraries.

### `pigoune-app`

The application never decides anything on its own: it displays the library and asks the core
to change it.

- `application.rs` and `window.rs` hold the application, its actions and the main window,
  which ties the sidebar, the grid, the details panel and the preview together.
- Each widget has its own module (`sidebar.rs`, `asset_grid.rs`, `asset_details.rs`,
  `asset_preview.rs`, ...) and, when it has a fixed layout, a Blueprint file in `ui/`.
- **Filters are defined once.** `filter_choices.rs` builds the filter checkboxes used both by
  the Filters popover and by the smart collection window. A new filter is added there, to
  `AssetFilter` in the core, and to `smart_criteria.rs`, so that smart collections can always
  save every filter.
- **Open With.** The launcher lists the image types the library accepts (`MimeType` in the
  desktop entry, kept equal to `AssetFormat::ALL` by a test) and passes the chosen files
  (`%F`); the application has the `HANDLES_OPEN` flag, so GNOME's `Open` call, or a second
  command line, reaches the running instance. `application.rs` hands the paths to
  `PigouneWindow::import_from_outside`, which imports them through the same code as a drop,
  outside any collection: it closes the preview, goes to All when the current view takes no
  files, refuses while the editor is open or an import is running, and keeps the paths until a
  library is shown when none is open yet (the window shows the library of the last session
  first, and the paths are imported when it appears).
- **GNOME search.** `search_provider.rs` answers the shell's `org.gnome.Shell.SearchProvider2`
  calls with the library search of the core. It registers its object on the shared session
  connection and then owns its own bus name, `<app id>.SearchProvider`, so the object always
  exists before the shell's first call (the application's main name is taken on another
  connection, too late to answer a cold start). With a
  window open it reuses the window's library, because a library is locked by one opener at a
  time; otherwise it opens the last library for the length of one call and releases it, and the
  service quits after a short idle time. Results carry a small thumbnail as image data, since
  the shell cannot read files inside the Flatpak sandbox. `data/` installs the provider
  description, the D-Bus service file and a `DBusActivatable` desktop entry. While no window is open, the library stays open for five seconds after a request, so that each letter does not open it again; it is released before a window is created.
- **Search pills.** `query_pills.rs` shows a query as words joined by "and" or "or", under the
  search field and in the smart collection window. It relies on `query_groups` and
  `query_text` from the core, which also drive the search, so both always agree.
- **Signs in the search.** `query_terms.rs` in the core reads each word once (`QueryWord`): a
  leading `-` leaves out what contains it, a leading `#` asks for an exact tag, and falls back to
  plain text when no tag has that name. They live in the search text, so a smart collection
  keeps them without a new library format. The names of collections are compared on their own
  (`assets_filed_under`), outside the texts kept in memory for each asset, so filing assets
  never makes those texts stale.
- **Choosing a place by its name.** `choice_dialog.rs` is the one window behind "Add to a
  Collection", "Move to a Collection", "Go To" and the choice of a tag to move or merge another
  one into: a field, a list and, when it applies, an offer to create what was typed. That offer
  always comes last and never answers the first Enter on its own, so a typing mistake cannot
  create anything. `collection_chooser.rs`, `tag_chooser.rs` and `place_chooser.rs` only say what
  to list.
- **Returning to a place.** `view_places.rs` remembers, for the open library only, how far each
  view was scrolled and in which order. `asset_grid/view_mode.rs` goes back there once the new
  rows are measured, and gives up as soon as something is selected.
- **Last backup.** The date of the last backup is a setting of this computer (`last-backups`,
  by library path), not a part of the library: a restored library would otherwise carry a date
  that says nothing about its own copies.
- Almost every symbolic icon of the interface comes from the GNOME icon theme, Adwaita. The
  exceptions are the icons of collections and of the annotation tools, described below, and the
  mosaic view button, `view-mosaic-symbolic.svg`, drawn for Pigoune on the same 16 px grid. `icon_theme.rs`
  keeps Adwaita even when the system uses another icon theme, so the icons look the same on
  every distribution and match the screenshots and the user guide.
- The icon choice for collections and the tools of the annotation editor use the bold weight of
  [Phosphor](https://phosphoricons.com) (MIT, license in `crates/pigoune-app/icons/`), copied
  unmodified into `crates/pigoune-app/icons/scalable/actions/` and embedded through
  `resources.gresource.xml`. `collection_looks.rs` lists them by theme; a test checks that each
  one is embedded. The gray default folder stays the Adwaita one. Phosphor drawings leave about
  6 % of margin on each side, while Adwaita icons fill their whole 16 px box, so
  `show_icon` in `collection_look_dialog.rs` displays the collection icons at 18 px (class
  `phosphor-icon`) inside a fixed 18 px slot, which gives both families the same visual size
  and keeps the labels of the sidebar aligned.
- Small pure helpers (sorting, layout math, text formatting) sit in their own modules with unit
  tests, for example `asset_sort.rs`, `grid_columns.rs`, `tag_cloud.rs` or `asset_facts.rs`.
- Inside Flatpak, folders chosen in the file chooser arrive as document portal paths
  (`/run/user/<uid>/doc/<id>/...`). `host_path.rs` asks the portal for the real location, which
  is only shown to the user: the library is still opened through the portal path. Since
  xdg-desktop-portal 1.22.2 the same folder can also arrive as `/run/flatpak/doc/<id>/...`, an
  address that only exists inside the sandbox: `known_everywhere` turns it into the first form,
  and every path that is compared, remembered or given to another application goes through it.
- **Files given to other applications.** The portal refuses to hand over a file that already
  belongs to its document system, and a document address is only readable by the application it
  was made for. For a library opened through the portal, `handed_files.rs` therefore offers two
  things when files are dragged or copied: their real addresses, for receivers that can read the
  disk, and private copies in the cache folder of Pigoune, which the file transfer portal
  accepts. Both are worked out off the main thread, and the private copies are only made when a
  receiver asks for them. They follow the same lifetime as the other export copies.
- **Update banner.** Inside Flatpak, `flatpak_updates.rs` asks the Flatpak portal for an update
  monitor, which checks the repository Pigoune was installed from. Pigoune gets no network
  access of its own. `update_news.rs` turns the portal signals into a state (available,
  installing, installed, failed) and `update_banner.rs` words it; the banner installs the
  update through the portal, then starts the new version with the portal's `Spawn`. Outside
  Flatpak, nothing is watched.
- **AppImage.** `packaging/build-appimage.sh` installs with Meson into an `AppDir` and copies
  into it the libraries of the build system, including the C library and its loader, the image
  decoders of glycin, Ghostscript, Tesseract with its language models, the Adwaita icons, the compiled schemas and the translations
  of GTK (taken from the language packs of Ubuntu, bound by `translate_bundled_toolkit` in
  `application.rs`), and the libheif modules that read and write AVIF and read HEIC, found through `LIBHEIF_PLUGIN_PATH`. Each bundled program is a small script that starts the real one through
  `usr/lib/launch`. That script uses the bundled C library, kept apart in `usr/lib/glibc`, unless the
  system has a newer one: the graphics drivers of a newer system need its own C library, and without
  them GTK would fall back to drawing without the graphics card. `AppRun` sets `PIGOUNE_APPDIR`, which `config.rs` reads to find the translations and
  the fonts inside the image and to restart through `AppRun` (`this_program`). It also points
  glycin at decoder settings rewritten for this launch, in a folder named after its process so that a
  second launch leaves the first one alone, and sets `GLYCIN_DISABLE_SANDBOX`, because the decoders
  could not find their libraries inside the `bwrap` sandbox: images are decoded without it. `AppRun` also sets `GSK_RENDERER=ngl` unless the user chose another renderer, because GTK's default Vulkan renderer draws a black window when only a software Vulkan driver exists, as in virtual machines and on the AppImage catalog's test system. The copy of the desktop entry at the root of the `AppDir` gets the
  `X-AppImage-*` keys, with the version read from `meson.build`; the update information
  (`gh-releases-zsync`, latest release of the repository) is written into the `.upd_info` section of
  the runtime, and `zsyncmake` produces the `.AppImage.zsync` file attached to the release.
- **What is new.** `whats_new.rs` opens a short window the first time a newer version starts:
  the last version seen is kept in the settings, and `decide` (pure, tested) tells whether to
  show it, only remember the version (first installation, preference off, a version without
  points) or do nothing. The points of the running version live in the code, so they are
  translated in every language of the interface like the rest of the texts.
- **First launch.** `first_launch.rs` is the one place that decides how Pigoune looks to a brand
  new user: a short table of settings and their first values. It is applied once, at start-up,
  and only when no setting has ever been saved; anyone who has already used or customized
  Pigoune sees no change, and the new user's later choices are never overridden. Internal state
  (last version seen, last library...) stays out of the table, and a window size is capped to
  the screen.
- **Annotation editor.** `editor.rs` is a page of the main window (the `editor` page of its stack,
  like the preview), reachable only inside an open library. One panel holds the tools
  (`editor_tool.rs`: the icon, the label and the identifier of each tool, shown as a small grid of
  icons with the name and the shortcut as a tooltip), the settings of the active tool, the layers
  and the frame: it sits on the right of the canvas (`PigouneZoomView`, shared with the preview), as
  a full-height pane with its own header bar and the same width and background as the details pane
  of the library, and, in a narrow window, becomes a bottom sheet raised from a bar that recalls the
  tool (the save and output buttons then move into the single header bar). The library actions are
  disabled while it is shown.
  - **The tools.** The tools are described by data, so that a tool or an option is cheap to add and
    old documents keep working: `annotations/tools.rs` lists, for each tool, its kind, its geometry
    (two points, box, polyline, anchor), its outline (for the clicks) and its options, and each
    option (`annotations/options.rs`) has a kind (color, opacity, number in a range, choice in a
    list, toggle), a default and, optionally, the condition that shows it (a toggle that is on, a
    choice made or avoided in a list), so that the panel never offers a setting that would change
    nothing. A shape (`annotations/shape.rs`) is a kind, a geometry and a free dictionary of
    options: a missing or invalid option reads as its default, an option or a field of a newer
    version is kept untouched, and the document reads the same as before. The panel of settings is
    built from the sheet of the tool (`editor_options.rs`), the drawing is a table of renderers by
    kind (`annotation_render.rs`), and the last options used with each tool are remembered. Tests
    make sure that every tool has a button, a renderer, a label for each option and for each choice,
    and that every default is valid.
  - **Editing logic.** The editing logic lives in the core, without any interface, so it is tested
    automatically: `annotations::EditSession` holds the document, the selection and the undo and
    redo history (a whole drag or slider gesture is one change), `annotations::geometry` the shapes
    (drawing from a drag, hit testing with a tolerance, handles, moving and resizing, the arrow
    head, the dash pattern), and `annotations::Interaction` turns pointer events and the active tool
    into those edits (a freehand stroke gathers its points while the pointer moves, then is
    simplified with a small tolerance when released, and an anchored badge follows the pointer until
    it is released, and text is typed in a real text field laid over the canvas, placed and sized
    from the zoom, so that accents, composed characters and several lines work like anywhere else;
    the core never measures text itself, the interface gives the session a measurer based on the
    same font layout as the drawing, with a rough estimate as the fallback for tests). The number of
    a numbered step is never stored: it is the rank of the step among the steps of the document, counted from
    the last badge whose `start` option gives a number (0 for the usual rank), so
    deleting one renumbers the others and tells the cursor to show, and `annotations::CropEditor`
    does the same for the crop frame (clamped to the image, a minimum side, handles, moving, and
    fixed ratios that survive every drag; while the frame covers the whole image, a drag inside
    draws a new one, and `shown_handles` keeps the squares inside the image, where they are also
    grabbed).
  - **Masks.** Blur and pixelation are objects that mask everything drawn before them, the image and
    the earlier annotations (the interface replays that scene under the mask, drawn once and kept in
    a small cache as soon as another blur lies below; a pixelation is a reduced copy of the scene
    enlarged without smoothing, kept in a small cache), and an annotation drawn after a mask stays
    sharp. The `cover` option of a pixelation replaces the cells by one fixed color, never taken from
    the image and drawn over whole pixels, so that nothing is left to work out; such a cover is saved
    with the largest cells, which is what an older version draws. A blur whose reach goes beyond the image first stretches the edge rows of the image
    outwards (`append_edge_extension`): what lies outside the image counts as empty, so without it
    the blurred copy became partly transparent near an edge and let the sharp image show through,
    the more so with a large radius (1 to 150). The original image is never modified, so a blur or a
    pixelation stays an annotation like the others: it can be moved, changed, hidden and undone at
    any time, and a hidden one is only reported when the image leaves Pigoune or goes into another
    image (a dialog before a copy, an export, an opening with another application, a wallpaper, a
    backdrop or a placed image, a refusal to drag it out; see below).
  - **Still annotations.** The drawing of an annotation that depends on nothing below it is kept from
    one frame to the next in the `PixelCache` and dropped as soon as a frame does without it. GTK
    keeps a picture of every path it meets for a while: tracing all of them again at each frame
    filled the memory with identical pictures.
  - **The final image.** The final image (`annotation_export.rs`) replays the same drawing on the
    untouched image: the crop picks the region, and the result is rendered and read back tile by
    tile (`tiled_render.rs`, 2048 pixels at most; a yielding variant keeps the window responsive for
    large images) so that large captures work. Each tile knows the part of the image it shows,
    because the Cairo renderer forgets a shadow when the card that casts it lies outside the tile: the
    shadow is then drawn as a blur. The output button of the editor copies it to the
    clipboard or exports it as a PNG through the file chooser of the system.
  - **Settings of the tools.** `annotations::ToolMemory` keeps the last settings of each tool.
    Strokes, texts and badges start larger on an image over 1080 pixels, a mask over 800
    (`ToolDefinition::starting_options`). The settings are written as JSON in the `editor-tools`
    setting at the end of a gesture, except the strength of a mask and what belongs to one annotation
    (rotation, curve, words), and a value the option refuses is left out when they are read back.
  - **Dressing.** A document can also hold a dressing (`annotations/dressing.rs`): a background
    (gradient, plain color or transparent), a margin, rounded corners and a shadow, kept as shares
    of the capture so that they suit any size. It is edited by the Backdrop tool:
    `editor_backdrop.rs` is the part of the editor that adds, changes, hides and removes it,
    `backdrop_panel.rs` its settings, and `annotations/matched_gradients.rs` makes six gradients
    from the dominant colors of the image. The last settings are kept as JSON in the
    `editor-backdrop` setting (`annotations/dressing_memory.rs`), a matched gradient being
    remembered by its place so that it follows the colors of the next image. A picture of the
    library used as a background is chosen in `picture_picker.rs`, and a reduced JPEG copy of it is
    kept as a companion file in the folder of the asset (`library/companions.rs`), named after its
    content (`annotations/companion.rs`: any other name is refused, so a document can never point
    outside that folder). The copy is written before the document and removed with the next save
    that no longer names it; it follows the asset in the backups, the trash and the drafts, and the
    library check does not report it. An image placed by the Image tool (the `picture` annotation)
    is kept in the same way: `AnnotationDocument::companions` lists both, hidden annotations
    included, and copying such an annotation to another image takes its picture along. The blurred background is drawn from the image with
    its blurs and pixelations only: no other annotation shows in it, and what is masked cannot come
    back. A format (square, 16:9, banner)
    only adds background, up to a size that can be drawn. The frames (`annotations/capture_frames.rs`)
    are grouped in four families; each one only declares the room it takes around the image, in
    hundredths of its reference side, and whether it follows the rounded corners. `capture_frame.rs` draws
    them under the image, which they never cover, with one or two files per family (`frame_windows.rs`
    and `frame_apps.rs`, `frame_devices.rs` and `frame_screens.rs`, `frame_paper.rs` and
    `frame_boards.rs`, `frame_effects.rs`) and the tools of `frame_pen.rs` and `frame_hand.rs`
    (lines that look drawn by hand, always the same for the same image);
    `frame_menu.rs` offers them with previews made by the same code. A second capture is another companion,
    shown beside the image or fanned out with it: the two captures are then turned,
    and nothing else is: annotations, handles, guides and the field where a text is typed stay
    straight in the coordinates of the final image (`Leaning`). Only the crop tool lays the image
    flat, without what belongs to the second capture (`EditSession::document_while_cropping`). `annotations::arrangement` knows where the two captures
    are; when the backdrop or the crop changes, `EditSession` carries each annotation with the
    capture below its center (a blur centered in the margin with the capture it hides), scales its
    lengths with it, or keeps it at the edge of the frame or margin it was near, in the same change
    of the history. `rests_on` keeps the place the user chose and its arrangement, so each
    adaptation starts from there, and an annotation whose capture left waits for it, even when
    other captures (the last four) took its place in the meantime; moving the
    annotation forgets it. `arrangement::stacked` keeps together what is stacked: a blur follows
    the placed picture below its center, and what a blur hides follows the blur, but two annotations
    that only meet because the backdrop changed stay apart. Ready-made and saved styles
    (`dressing_styles.rs`, kept in the `editor-backdrop-styles` setting) never contain a picture:
    it belongs to one image. A picture whose blur or pixelation is hidden is only used after the
    same question as an export, saving waits for a picture being prepared, and a result is not
    cached while a companion that exists cannot be read. A whole slider gesture
    is one change of the history. The canvas (`PigouneZoomView`) takes a `Framing`: the area it
    shows, the part of it that is the image and the radius of its corners; the editor draws the
    background and the shadow under the image with the code of the final image. The final image draws the
    background and the shadow first, then the image and its annotations. `annotations::Overflow`
    is the only place that decides whether an annotation may go over the margin: every one may,
    except one that a side moved by the crop leaves outside. The crop an annotation was
    placed in is kept with it when it goes past that crop (`placed_in`), so moving it shows it again
    and undoing hides it; a wider crop widens that place, so that a narrower one leaves an
    annotation of the image outside. A crop never cuts what lies on the second capture or in the
    margin. The drawing, the click and the text search all ask it. `Page::append_around`
    draws what stays on the image under one clip at its corners, and only what goes past them outside
    of it, so an image where nothing sticks out is drawn as if annotations could not overflow;
    without a dressing the drawing is exactly the one above. A blur or a pixelation that leaves the
    rectangle of the capture, or that covers an annotation going past a round corner, no longer works on the image alone but on everything below it, painted
    by `Behind` (background, shadow, frames, second capture), then the image and the earlier
    annotations, into a texture kept in the `PixelCache`. That texture is always opaque, white under a
    transparent background, and its background goes further than the canvas, so that nothing sharp
    can show through the soft edges of a blur. With a backdrop, a spotlight dims the whole final
    image; on a transparent background its veil is masked by what is drawn below it, so empty places
    stay empty. The Cairo renderer forgets the sides of a tilted shadow and turns a tilted blur
    twice, so there the shadow of a tilted capture is a small picture that is turned (`Sight`). The
    shadow is computed at the size of the result, because a blur does not follow the scale of a
    snapshot. `AnnotationDocument::final_size` is the only place that turns a crop and a dressing
    into the size of the result. A dressing that this version cannot read is kept untouched and not
    drawn.
  - **Saving and drafts.** Saving sends the untouched image of the editor (always re-encoded as PNG)
    and the document to the window, which, for a new capture, imports that image under a dated name
    with `Library::import_with_annotations`, tags the new asset "capture", shows it selected in the
    grid and refuses an image that is already stored by naming the existing asset, and, for an image
    that is already in the library, only saves the new document (`Library::save_annotations`, an
    empty document removes it); the annotated image is never stored as the asset, it is a render
    made from the original and the document and kept in the cache (see the annotated assets below).
    Leaving the editor with unsaved changes asks for a confirmation. A capture that is being edited
    survives a crash or a closed window: shortly after each change the editor writes a draft in the
    data folder (`capture_draft.rs`: the untouched image as a PNG and the document, the document
    being written to a temporary file first and then renamed), the window flushes it when it is
    closed during an edit, and the next time a library is shown Pigoune offers to resume it (the
    restored session counts as unsaved) or to discard it; saving, discarding and leaving without
    changes clear it.
  - **Annotated assets.** An annotated asset keeps its own file, which is the untouched original,
    and its document of annotations is attached to the same record (`asset_annotations`); the grid,
    the thumbnails, the preview, the copy, the export and the drag use a render of the original with
    the document (`annotated_files.rs`, a PNG kept in `cache/annotated/` under a key made of the
    content hash, the document and `RENDER_VERSION`), while the duplicates, the colors and "Show
    Original" (which opens the file manager on the untouched file stored in the library, through
    `FileLauncher::open_containing_folder`) use the original. "Show in Files" shows that same real
    file for an asset that is not annotated; for an annotated asset it shows a clean copy of the
    annotated image, prepared like the copy of "Open With…" (`Library::opening_copy_checking`, in
    its own folder with a bounded lifetime), without the question about hidden effects. The details
    panel and the context menu add "Annotate…" (Ctrl+E), which reopens the original with its
    document in the editor; saving updates the document of the same asset. In the detailed preview,
    a button shows the original while it is held (see below). Editing an existing asset
    never changes it before saving; its unsaved annotations are kept in a folder of their own
    (`item_draft.rs`, `annotation-drafts/` in the data folder, one folder per asset), with the hash
    of the image and the annotations saved at that time. They are offered when the library opens or
    when the asset is annotated again, only if both are still the same, and saving, discarding or
    undoing everything removes them. The draft of a capture is never involved.
  - **Pasting and screenshots.** "Paste and Annotate" (Ctrl+Shift+V by default, in the import menu,
    a customizable shortcut) reads the clipboard like the paste of the library, takes the image (or
    the only file that is an image) and opens it in the editor, refusing images of more than 8000
    pixels on a side; the editor opens an image from a file or from a texture alike. Taking a
    screenshot (`screenshot.rs`) asks the Screenshot portal for an interactive capture over the
    session bus, as the wallpaper code does with its portal: the window hides while the portal
    chooses the area, the answer (a file URI, a cancellation or a failure) is waited for through a
    channel, the file is read (and removed only when the setting described below is on), and the image goes to the editor like a pasted one; no
    Flatpak permission is needed. The same request is reachable from the import menu and a
    customizable shortcut (Ctrl+Shift+S), from the command line (`pigoune --capture`, forwarded to
    the running instance or served by a fresh one that reopens the last library whatever the
    preference says) and from the "Take a Screenshot" action of the launcher icon, which runs that
    command; a desktop that binds a global shortcut to the command gets the same behavior.
  - **Constraints and rotation.** Holding Shift while drawing constrains the shape
    (`geometry::constrained_end`, applied by `Interaction` when it was told so by the editor, which
    reads the modifiers from the drag gesture of the canvas): a box becomes a square or a circle, a
    segment snaps to the multiples of 45 degrees. Shift already held when a pen or a highlighter
    stroke starts makes it straight; pressed later, it changes nothing. While a shape is moved it
    keeps one axis, guides included, and on a corner handle it keeps the proportions
    (`geometry::proportional_target`). A rectangle, an ellipse, a text, a bubble, a placed image, a blur
    and a pixelation have a `rotation` option (degrees clockwise from -180 to 180, 0 by default,
    around the center of their box, which for a text is the box measured by the interface); a line,
    an arrow, a pen stroke and a highlighter have no angle, and turning one moves its points around
    the center of its bounding box (`geometry::turned_points`), so that an old document and an old
    reader need nothing new. A turned object draws its selection frame and its eight handles turned,
    and a round handle above the frame (`Handle::Rotate`, three reaches above the top edge) starts a
    turn that `Interaction` follows from the angle of the pointer around the pivot, by steps of 15
    degrees while Shift is held; each drag starts again from the shape as it was at the press, so
    repeated turns never add up errors, and a drag is one undo step. Hit testing and resizing work
    in the turned frame (the pointer is turned back around the pivot, and the opposite side stays in
    place in the world), and snapping is not used for a turned object. The drawing turns the
    snapshot around the pivot, except for the masks: a blur or a pixelation keeps drawing the scene
    in its normal orientation and only its outline is turned (a clip filled with the turned
    rectangle), so that the strength of a blur never depends on its angle.
  - **Speech bubbles.** A speech bubble (`bubble` tool, `annotations/bubble.rs`) is a box like a
    rectangle, with a `form` option (oval, rounded rectangle or cloud) and a tail whose tip is
    stored as two fractions of the box measured from its center (`tail_x`, `tail_y`, limited to one
    box size beyond the edge), so that it follows moves, resizes and turns; its handle is set by the
    drag (`is_set_by_handle`) and has no row in the panel. The outline is a polygon computed in the
    core, without any interface: a narrow curved tail merged into the oval (straight on the rounded
    rectangle), or, for the cloud, a row of circular bumps (`bumps`: small or medium) followed by
    two or three shrinking circles that lead to the tip; each part is filled and stroked by the
    usual code, so dashes, the hand-drawn look and opacity apply, and a shadow is either the usual
    soft one or a hard black copy offset behind it (`shadow_style`). The text is centered in a box
    inside the shape, typed in the same overlay as a text with centered lines, and drawn with Pango
    in Comic Neue (embedded in `data/fonts`, registered at start-up by `fonts.rs` and installed with
    the application) or in the normal font (`lettering`); an old reader keeps the unknown annotation
    untouched without drawing it.
  - **Shortcuts, spotlight, arrows and colors.** Each tool has a one-letter shortcut
    (`EditorTool::shortcut`, shown in its tooltip) handled by the editor when no text is being typed
    and no Ctrl, Alt or Super key is held. The spotlight tool dims everything but a rectangle, a
    rounded rectangle (the corners round a quarter of the shorter side) or an oval (a veil filled
    with the even-odd rule over the whole image, so it needs the scene of the drawing to know the
    image size); it hides nothing, so it is not a mask. Arrows can be curved and tapered with two
    options of their sheet: `curve` bends the shaft as a quadratic curve whose control point is
    offset from the middle of the segment (the head follows the tangent, clicks and bounds follow
    the curve) and `shaft` makes it thin at the tail and thick at the head. Three more styles come
    from the sheets: a numbered step can count in letters (`step_label`, A to Z then AA, always
    derived from the rank), a text can sit on a bubble (the color of the text becomes the bubble and
    the letters take a contrasting ink) and carry an outline (the layout drawn a few times around,
    in the contrasting ink), and every drawn tool (rectangle, ellipse, line, arrow, pen, step, text)
    has a shadow toggle that wraps its drawing in a shadow node scaled to the image width; masks,
    spotlight and highlighter have none. Every color row of the panel ends with an eyedropper
    (`OptionEvent::PickColor`): the next press on the canvas samples the pixel under the pointer by
    rendering it alone, with the backdrop when it has one, into a 1 by 1 texture (`color_sampler.rs`, so the whole image is never read
    back) and sets the color of the option that asked, through the usual path; Escape cancels. A
    color that is not in the palette checks the free color swatch, which shows it.
  - **Snapping and layers.** Moving an object snaps it to guides (`annotations::snapping`, pure and
    tested): its left, middle and right lines (top, middle and bottom for the other axis) are pulled
    onto the edges and middle of the image and of the other objects when closer than 6 screen
    pixels, `Interaction` applies the pull while an object is dragged and exposes the guides that
    the overlay draws as thin lines; holding Alt turns the snapping off. The order of the layers is
    the order of the objects of the document: four buttons of the panel (and Ctrl+], Ctrl+[ with
    Shift for the extremes) bring the selected object forward, backward, to the front or to the
    back, as one undoable edit (`EditSession::move_selected`), and the number of a step follows its
    new place. A layer is renamed by a double click on its name, or by a second click on the
    selected layer once the double-click time has passed (`rename_click.rs`), and its name can be
    dragged like its grip.
  - **Crop and canvas.** A crop is a property of the document, not an object: the rectangle kept
    from the untouched original is one undoable edit of the session, and the view shows only that
    region. `PigouneZoomView` can show only a region of the image and gives the editor an overlay
    drawn in image coordinates and a pointer handler that claims a drag, so that dragging pans the
    image only when no tool takes it; the middle button always pans it. The editor uses the zoom
    keys of the preview.
  - **Pointer.** Every tool shares one pointer engine: with a drawing tool, `Interaction::press`
    always starts a new annotation, even inside or on the edge of an existing one, and no handle can
    be reached. With the selection tool, or while Ctrl is held with any tool, it first looks at the
    handles of the selected object (the eight scaling handles of a box, a stroke or a badge corner,
    the two ends of a segment, the curve handle of an arrow, the tail of a bubble and the rotation
    handle), then at the topmost object under the pointer (`EditSession::pick`): an object that is
    not selected is taken by its outline, or by its inside when it is filled or has no outline of
    its own (`HitMode::Outline`), and the selected one by its whole inside (`HitMode::Body`).
    Objects that lie entirely outside the crop, texts included, cannot be picked unless they show
    over the backdrop. The curve handle
    sets the `curve` option from the distance of the pointer to the chord and a double press on it
    straightens the arrow; a stroke is scaled in its bounds and a badge changes its `size` within
    its limits (8 to 120), each as one undoable edit. A text has the eight handles of its measured
    box (`handles_with_extent`, because the core knows the size of a text only through the measurer
    of the interface): dragging one scales `font_size` in proportion, within its limits (8 to 200),
    keeping the opposite corner or side in place (`resized_text`). A text too small on screen for
    eight squares keeps its four corners, slightly apart from the letters (`shown_handles`, shared
    by the drawing and the pointer; dragging one never makes the shape jump). A press that trembles
    by a third of the reach of a handle is still a click. Snapping and guides use the
    final image (the crop, or the whole image, with its backdrop) as `Snapping::area`, and the
    captures that are not turned. The arrow keys nudge the
    selection (a series of nudges of the same object is one undo step) and Ctrl+Shift+D duplicates
    it (Ctrl+D stays the favorite shortcut of the library) (`EditSession::nudge_selected`,
    `duplicate_selected`), unless the focus is in the settings panel, whose scrolled window reports
    no minimum width so that the side panel keeps a constant width whatever tool is shown. The
    nearest handle in reach wins when several are close, as on a tiny region. A drag that the
    toolkit cancels (the `cancel` signal of the drag gesture) is rolled back by
    `Interaction::cancel`. The shaft of a curved arrow is the exact sub-curve of the clicked curve,
    cut where the head starts.
    Several annotations can be chosen at once with Ctrl+click or Ctrl+A (`session/group.rs`): the
    session keeps the last one as `selected` and the rest beside it, and an action on the group is a
    single `Edit::Together` in the history. A group has no handles, no order and only one setting,
    its color (`GROUP_SETTINGS`, which is never the kind of a saved annotation), so the saved format
    does not know about groups. A copied annotation stays inside Pigoune (`EditSession::paste`).
  - **Hand-drawn look.** Five tools (rectangle, ellipse, line, arrow, speech bubble) have a
    hand-drawn look (`roughness`: precise, sketchy, very sketchy; precise is the default and is the
    exact drawing of earlier documents, so a shape without the option reads as before). It is
    computed in the core, pure and tested without a screen, from the clean geometry, a level and the
    seed of the shape. A rectangle, an ellipse, a line and a bubble are drawn in ink
    (`annotations/ink.rs`): the result is not a line to stroke but the outline of the stroke itself,
    to fill. `ink/course.rs` cuts the clean outline into smooth sections at its corners,
    `ink/gesture.rs` follows them in one continuous gesture with a slow drift that depends on the
    distance travelled, and `ink/ribbon.rs` gives that gesture a living thickness; a solid stroke
    gets a finer second one (two for the strong level, except on a cloud), which meets the first at
    the corners of a bubble and crosses beyond the corners of a rectangle, and a closed outline goes
    on a little past its start (a cloud and a tiny loop close exactly). A dashed or dotted line is a
    single gesture: `ink/dashes.rs` cuts it along its whole way, centered on the corners and on the
    bumps of a cloud. Every piece turns the same way and all of them are filled at once with the
    winding rule, so that a transparent stroke is never darker where it crosses itself, and the fill
    of the shape follows the drawn stroke (`Ink::inside`). An arrow keeps the older and calmer
    tremor (`annotations/sketch.rs`): slightly moved quadratic and cubic curves that go through the
    same stroke and dash code as the precise drawing. The seed (`seed`, a number kept in the options
    of the shape without a row in the panel) is given to a new annotation from its identifier, is
    added in the same undoable edit that first chooses a hand-drawn look, and is kept by a
    duplicate, a move, a resize, an edit and undo or redo; the drift of the hand depends only on the
    seed and on the share of the way travelled, so that resizing deforms a shape smoothly instead of
    redrawing it. The drift grows with the shape, so the click zone of a very large one is widened
    to what the hand can reach (`Nib::farthest_drift`). Selection, handles, snapping and hit testing
    keep using the clean geometry. Blur, pixelation and spotlight never get a hand-drawn edge or a
    dashed one: they must hide completely. `RENDER_VERSION` became 5 when the ink replaced the older
    tremor for every shape but the arrow, including the shapes already drawn, and 6 when the outline
    of a text started to fade with its letters; a library forgets, when it is opened, the renders of
    any other version, so every annotated image is drawn again once. Changing `ink.rs` or
    `sketch.rs` changes the drawing of every existing hand-drawn shape: tests pin the strokes of a
    fixed seed so that it cannot happen silently, and `RENDER_VERSION` must be raised with it.
  - **Panels and messages.** The panels of the editor never change the drawing: the properties and
    the layers are always shown, one above the other with a draggable divider in the wide layout and
    as two tabs in the narrow one, the tools fold behind their heading only in the narrow layout,
    where their names also show (`show_tools`), the whole sidebar can be hidden (button of the left
    header, F9; the save, copy and capture buttons then move to the left header like in a narrow
    window), and none of it touches the session, the selection or the active tool
    (`editor_panel_tests.rs`). Three states are remembered in the settings (`editor-sidebar-hidden`,
    `editor-tools-expanded` for the narrow layout, `editor-properties-height`). A message never takes a place in the layout of
    the canvas, because a banner would resize it and refit the zoom: the information goes through
    the toasts of the window and the questions are modal dialogs, and a test fails if a banner comes
    back into the editor. Hiding a blur or a pixelation layer shows nothing at all (a test counts
    the notifications and checks that the canvas keeps its zoom and its place); the warnings are
    given when the image leaves Pigoune, before a copy, an export or an opening with another
    application (a dialog that names the hidden effects and offers to show them or to go on), and
    dragging such an image out is refused with a message and no way to go on. With a manual zoom,
    the zoom and the point of the image at the center of the view are kept when the canvas changes
    size; a fitted image stays fitted.
  - **Comparing with the original.** In the detailed preview, a button over the image shows the
    original of an annotated image for as long as it is held (`compare_hold.rs` is the pure state of
    the interaction, `asset_preview.rs` wires it): the original is the stored file of the library,
    decoded in the background when the image is shown (only on the first press above 50 megapixels)
    and kept for the time of that preview, and `PigouneZoomView` fades it over the annotated image
    in the very same frame (`comparison`, `comparison_progress`, a cross-fade), so that the zoom and
    the place of the image never change; with a crop, the cropped region of the original is mapped
    onto the frame. Any release, cancellation, loss of focus or of the window's activity, change of
    image or closing puts the annotated image back at once without an animation, and a result that
    arrives after the release is never shown. The click gesture also emits `stopped` after the
    double-click delay while the button is still held, so it is not a release. Nothing is written:
    no document, no file, no cache.
  - **Rendering tests.** The rendering is tested on pixels (`render_tests.rs`): a deterministic
    image goes through the real export and preview code (shapes, curves, text, layer order, crop,
    blur and pixelation before and after a move, masks, the PNG structure), under a throwaway
    Broadway display that `check.sh` starts and then requires, so a display that does not work fails
    the check; only when `gtk4-broadwayd` is not installed are these tests skipped, with a message.
- **Wallpapers.** `wallpaper_dialog.rs` is the framing window and `wallpaper_stage.rs` its
  virtual screen, drawn at the real resolution of a monitor listed by `screen_size.rs`. The
  framing math (fill, whole image, zoom around a point, snapping, the visible part) is pure and
  tested in `wallpaper_framing.rs`. `desktop_panels.rs` describes the bars of each desktop as a
  short list of shapes and words, drawn by `desktop_bars.rs`. `image_conversion::wallpaper`
  makes the final image with the raster operations of the core (crop, place, blur, gradient,
  tiles, mirror, dim), then `wallpaper.rs` hands it to the Wallpaper portal.
- Long tasks (imports, thumbnails) run off the main thread or asynchronously, so that the
  interface never freezes.
- Thumbnails (`thumbnails.rs`): a tile that appears asks for its thumbnail, and at most four
  loads run at once (`load_slots.rs`), a tile that leaves the screen giving up its load. A new
  thumbnail is shrunk on the processor in a background task, `RgbaImage::shrunk_to` in the core
  averaging whole blocks before the quality filter, and its PNG is encoded in the background
  too, so scrolling a library without thumbnails does not block the window.
- The flattened picture of an annotated image (`annotated_files.rs`) is prepared as soon as the
  image is selected, and `quick_png_bytes` compresses it lightly: copying a large photo does not
  have to wait, for a larger file. Copies, drags, Open With and Export To hand out that file;
  Convert and Export and the export of the editor write a smaller file with `png_bytes`, the PNG
  encoder of GTK run in a background thread, which is both faster and tighter than the one of
  glycin on photos.
- A single picture put on the clipboard, from the library or from the editor, is also offered as a
  PNG by `picture_provider.rs`, which compresses it lightly each time an application pastes it and
  sends it in pieces of 4096 bytes, so a slow receiver never blocks the window: a larger write can
  wait on a blocking pipe, and a buffered stream freezes GTK on X11 when it is flushed. Pictures
  with more than 8 bits per color, or outside sRGB, are left to GTK so that nothing is lost, and
  so is an encoding that fails or takes too long. A copied file that is already a PNG is handed out
  as it is, without its text notes (`png_without_notes` in the core), instead of being encoded again.
- A screenshot, or a PNG pasted from another application, keeps its own bytes in `NewPicture`
  (`new_picture.rs`): saving it writes them without their notes instead of encoding the picture
  again, and a draft that has to be written at once, when the window closes, falls back to an
  uncompressed TIFF.
- The desktop keeps its own copy of a screenshot. `taken_screenshot.rs` deletes it only when the
  person asked for it in Preferences, and must never be able to delete anything else, so it never
  searches. The file has to be the one the desktop named, a plain file with a single name, written
  after the request, unchanged since it was read, and Pigoune must already hold the picture on
  disk. It is first moved into an empty folder created next to it, checked again there, and only
  then deleted; when a check fails, it is linked back without replacing anything, beside its place
  if another file took it. A disk that cannot link files, such as FAT, could not give it back, so
  nothing is moved there. A single line of the module deletes a file, only ever inside that folder,
  and a test keeps it that way. `main` waits for a running deletion before the process ends.
- In the Flatpak, the document portal does not allow that deletion, so `screenshot_preferences.rs`
  asks for the folder of the screenshots once. `GetHostPaths` (portal 1.19 or later) then gives the
  real place of the screenshot inside that folder, and the file handed out by the portal has to
  disappear at the moment the copy is moved away, which proves that both are the same. Without
  these answers, nothing is deleted. `Fate` carries the reason why a copy stays, and `editor.rs`
  words it, so that the user knows what to do.
- Work repeated over many images goes through `InOrder` (`in_order.rs`), which runs a few jobs at
  once and gives their results in the order of the list: up to four images when a search for
  duplicates analyzes what is missing, up to three for Convert and Export, where
  `ConversionTurns` lets fewer large images be converted at once, to spare the memory.
- An animation waits for its next frame with `FrameClock` (`frame_clock.rs`), which takes the time
  spent decoding out of the delay, so it plays at the speed written in the file; after a long
  interruption it carries on from there instead of rushing. When an animation is too big to be
  kept whole, `FrameSource` keeps following the decoder instead of the few frames it kept, which
  would make it decode the beginning again at each turn.
- Files handed to other applications are planned from the database (`TransferPlan` in the core) and
  copied in a background thread. Copies made at the same time share the budget and the free space
  through `Reservation`, and never clean up the folder of one another (`Underway`). A drag starts
  once its copies are written (`drag_files.rs`): it waits up to 250 ms, and past that the
  pointer shows progress and the drag starts with the next movement after the last copy, so an
  application never receives a promise that it would give up on. Releasing the button or
  pressing Escape before that stops the copies and removes them. A tile gets a new
  `GtkDragSource` as soon as its drag is dropped, because GTK would otherwise end a drag that
  the receiver has not finished with a null pointer, which stops the application.
- The count of a single view comes from `Library::view_count`; `view_counts` is kept for the
  sidebar, where the smart collections are all counted from the same list of assets, narrowed for
  those limited to a collection.
- `build.rs` compiles the Blueprint files, the GResource bundle, the development translations
  and the settings schema, so that `cargo run` works without installing anything. It also
  merges the translations into the metainfo, which the About window reads to show what is new.

## Bundled programs

The Flatpak manifest also builds Leptonica and Tesseract (official source archives, versions and `sha256` pinned) and installs the most precise Tesseract models (`tessdata_best`) of the interface languages in `/app/share/tessdata`. The AppImage carries the same models, taken from the addresses and `sha256` of that manifest; the DEB and RPM packages use the lighter models of the distribution, which misread a little more often. Like Ghostscript, Tesseract is never linked: `crates/pigoune-core/src/ocr.rs` runs it as a separate low-priority process (one thread, a time limit, a bounded output, `nice -n 19`), so a crash or a hang on one image never reaches the application. The reading is off by default (`read-image-text`). When it is on, `image_text_reading.rs` renders each waiting image with the sandboxed decoder when `analysis_pace.rs` gives it a turn, more slowly while the application is used. A long image, such as a screenshot of a whole web page, is rendered larger, and `ocr_pieces.rs` cuts it into overlapping pieces read one by one, each word coming from the piece where it is whole. `ocr_page.rs` then prepares it: transparent backgrounds are filled, the contrast is set from the edges of the letters, small images are enlarged and tilted text is straightened. An annotated image is read from its flattened picture, so masked or cropped text is never kept, and the visible text typed in its annotations is added as it was typed (`annotations/typed_text.rs` leaves out what is masked, covered, cut by the crop or too faint to be seen). Saving annotations forgets the text and starts the reading again, and a result read from earlier annotations is dropped. The page goes to Tesseract through its standard input, so nothing is written to the disk. White letters over a picture get a reading of their own. A page that is hard to read or unevenly lit gets one more look at a page repaired by `ocr_light.rs`: grain is smoothed, or the light is evened out zone by zone, with sharper edges when the letters are already tall. `ocr_words.rs` turns each answer into words with their place and certainty, and `ocr_bands.rs` adds the rows of regular shapes that look like letters but were not read at all. Every line found is then checked: `ocr_lines.rs` cuts it out of the best page, erases the shapes that cross it (a logo next to the first letter would hide it), brings the letters to the size the reader prefers, and all the lines are read in one more run of Tesseract, without English when another language is chosen, because English has no accents. `ocr_spots.rs` keeps the readings by place: those of one place vote, so a word is given once, while a word shown at two places is kept twice. It also decides which words to trust, because textures and photos make the reader see stray letters: a word seen by a single look or disputed between two needs more certainty, a line needs a real word of three letters or more, and when an image only holds one or two words, they must be read with even more certainty. What stays doubtful is left out. `ocr_columns.rs` finally gives paragraphs side by side one after the other. Tesseract trusts the first language the most, so the interface language comes first and English last. When Tesseract fails, a blank control page tells a damaged image, which is not tried again, from a reader that does not work, which stops the reading without marking anything. A missing file or a reading that takes too long is not recorded either, and is tried again later. The reading stops while the system saves power (`GPowerProfileMonitor`, which goes through a portal in the Flatpak) and starts again afterwards. The text and its searchable words are kept in the disposable `visual-details.db` (table `image_texts`, tied to the content hash and to a recipe made of the engine version, the languages and the reading method, so a change in any of them reads the image again, new images first, then those that already have a text; for an annotated image the recipe also names the version of its annotations and that of the drawing rules, and a text read from another version is never found). **Read Again…** in the library window empties the recipes, so every image is read again while its previous text stays searchable. Turning the option off erases the table ten seconds later, at a calm moment, unless it is turned on again in the meantime; a library opened while the option is off is cleared the same way. The rows are overwritten (`secure_delete`), then `VACUUM details` gives the space back. The library search then also looks in those words. `image_text_invitation.rs` offers the option once, on the first search without results, then leaves a one-line reminder. Tesseract and Leptonica are released under the Apache License 2.0 and the BSD 2-Clause license, and the models under the Apache License 2.0.

The Flatpak manifest builds Ghostscript from the official source archive (version and `sha256` pinned in `build-aux/io.github.gor3pig.Pigoune.json`) before the application. It is configured without CUPS, GTK, D-Bus, X11, libpaper, Tesseract and libidn, and with only the drivers Pigoune needs (`png16m`, `pngalpha`, `bbox`, plus `pdfwrite`, which the PDF interpreter needs to link). Its fonts and resources are compiled into the single `gs` program in `/app/bin`; the helper scripts it installs are removed. Pigoune never links it: PDF, EPS and AI files are drawn by running it as a separate process (always with `-dSAFER`, a time limit, a bounded output, without the inherited `GS_OPTIONS`, `GS_LIB` and `GS_DEVICE` variables and at most two processes at once, all stopped when the application quits), so a damaged or hostile file can neither crash the application nor read or write files (older Ghostscript releases, such as 10.06 outside the Flatpak, still let a file write inside the temporary folder). The memory of that process is not capped: a hostile PostScript file can still use a lot of memory for up to 30 seconds. Ghostscript is released under the GNU AGPL v3 and stays a separate program next to the GPL code.

## The library format

A library is a self-contained folder that can be moved or copied to another computer:

```
My logos.pigoune/
├── library.db                      SQLite database: assets, collections, tags, metadata
├── files/
│   └── <xx>/<uuid>/<original-name>      one folder per asset, keeping the original file name
└── cache/
    ├── visual-details.db           detailed signatures for duplicates, recomputed when missing
    ├── thumbnails/<pixels>/<xx>/<uuid>.png   disposable, regenerated when missing
    ├── thumbnails/<pixels>-drawn/<xx>/<uuid>-<key>.png   the same for annotated images
    ├── annotated/<uuid>-<key>.png            flattened annotated pictures, disposable
    ├── export/<operation>/<name>             copies handed to other applications by a drag, disposable
    ├── clipboard/<operation>/<name>          copies offered by the clipboard, disposable
    └── open/<asset>/<operation>/<name>       copies opened with another application, disposable
```

- Paths stored in the database are relative to the library, which keeps it portable.
- Dragging assets out of Pigoune writes the copies into a folder of their own, `cache/export/<operation>/`, named after the start time and a random part. The folder is prepared as `.<operation>.partial` and renamed once every copy succeeded, so another application only ever receives complete files, and a path handed out once is never given to other content. An operation younger than two hours is never removed; one between two and twenty-four hours is removed only when the export budget (8 GiB) or the free space (at least 1 GiB or 5% of the volume must remain) needs it; one older than twenty-four hours is removed by the next export or the next opening of the library. If the space is missing, the new drag stays inside Pigoune and a message says so, and nothing recent is deleted to make room; a full disk and a full budget have their own messages. A drag that ends on the sidebar of Pigoune removes its copies at once, since no other application received them. No signal tells Pigoune when another application has finished reading, so these durations are a protection and not a guarantee: an application that keeps a path much longer than that can find the file gone.
- A copy that another application edited is never removed, in `cache/export`, `cache/clipboard` and `cache/open` alike. Just before removing an operation, `export_lifetime::remove_entry` compares it with its size record, written once the copies were complete: a plain file modified after that record, or more bytes than it gives, means that someone saved their work there, in the copy or beside it, and the whole operation stays. Nothing watches the folder, so copies that are not about to be removed cost nothing. Edited copies do not use up the 8 GiB budget of the next ones. They are not listed anywhere in Pigoune yet.
- Exports and conversions write into a folder that can be on a remote server, where a write, and even closing the file, can succeed although the server refuses the file (a full quota, for instance). `library/delivery.rs` therefore flushes every file, reads its size again, and at the end of the export reads the list of the destination folder once: a file that did not arrive is removed and reported as a failure. The flushes run on up to sixteen threads, since each one waits for the server.
- The export of the library and the export of one collection are the same plan (`library/library_export.rs`), rooted at a folder named after the library or after the collection. When it is asked for, `credits_table.rs` adds a CSV file (UTF-8 with a byte order mark, RFC 4180 quoting, texts that a spreadsheet would read as a formula neutralized) that lists the files that did arrive, never the notes.
- An image dropped from a browser may come with a fragment of HTML. `web_address.rs` takes the address of the image from it, without the user name, the query and the fragment, and `fill_empty_source` writes it only when the asset has no source.
- Copying assets to the clipboard works the same way in `cache/clipboard/<operation>/`: one folder per copy, prepared aside and renamed once complete, never reused, and counted together with the exports in the same 8 GiB budget and the same free-space reserve, with the same durations (an opening of the library now only removes unfinished work and what is older than a day). The content that the clipboard currently offers is registered before it is installed and is never removed, whatever its age, until a newer content has been installed: a copy that is refused for lack of space, that fails or that the clipboard rejects leaves the previous content and its files as they were (the folder of a copy that was rejected is removed at once, since nobody received it), and a message says so. An application that reads the file list long after the copy can still find files gone once the durations above have passed.
- Opening an asset with another application follows the same rules in `cache/open/<asset>/<operation>/`: every opening gets a folder of its own, prepared aside and renamed once complete, so an application that keeps a path never sees it replaced by another content (for instance the original of an image whose annotations were removed since), and an opening that fails leaves the previous copy alone. The folders of the exports, of the clipboard and of the openings share one budget of 8 GiB and one free-space reserve; a copy that was just opened is never removed before two hours, the content currently offered by the clipboard is never removed to make room, and opening a library only removes unfinished work and what is older than a day (copies written by earlier versions directly in `cache/open/<asset>/` are kept for the same durations). If the space is missing the opening fails with the usual message and nothing recent is deleted. Pigoune does not know when the other application has finished reading, so these durations are a protection and not a guarantee, and a launcher that reports success does not prove that the file was read.

- The `cache` folder is never followed through a link. When a library is opened, before anything is migrated or written, `cache`, its known entries (`thumbnails`, `annotated`, `export`, `clipboard`, `open`, `pasted`), the files of `visual-details.db` (the database and its `-journal`, `-wal` and `-shm` companions, which must be plain files) and the size and bucket folders under `thumbnails` must be plain folders or files: a link, a pipe or any other kind of item refuses the library with a message that names the entry, and nothing is deleted, replaced or written through it. The entry is never removed or replaced for the user: they can look at it, then rename or remove it themselves. The same rule holds while working: the export, clipboard and opening folders are refused instead of being replaced when they became a link, a thumbnail or a rendering is written with a temporary name that is created exclusively (an existing name, even a link, is never opened, so an interrupted write never blocks the next one) and an old ordinary temporary of that very asset is cleaned only after ten minutes, a rendering or thumbnail whose destination is a link is refused instead of replaced, and every cleanup (stale renderings, thumbnails regrouped into buckets, files of a deleted asset, expired copies, the pasted image folder, the cache clearing) removes plain files only and leaves any link where it is, so an expired copy that holds a link stays in place, emptied of its plain files, and stops being counted in the budget only once none is left (a plain file that could not be removed keeps the whole copy counted). Reading follows the same rule: a thumbnail or a flattened rendering that is not a plain file is never loaded, and a flattened rendering is never copied, exported, put on the clipboard or opened with another application (the core looks at the file without following links, opens it, and compares what it opened with what it looked at before reading a byte; a link, a pipe or a folder in its place is refused, never replaced by the original image). A thumbnail in the way is not read or written, and the picture is drawn from the original in memory instead. This is a check followed by an operation on a path, not an atomic guarantee, and the loader of images used for the display opens the path itself, so a swap in the short time between the check and the read of a thumbnail is not excluded: a process of the same user that can rewrite the library folder while Pigoune runs could still swap an entry for a link between the check and the operation, which would need file descriptors held open and relative system calls to close, and such a process already has the rights of the user. `files/` and `library.db` have their own rule, described next.
- The originals are never read from a place that the record of the asset does not own. The path of an original comes from `stored_path` in `library.db`, which a library received from someone else can fill with anything, so it is never joined to the library folder as it is: `Library::original_of` accepts only the exact form `files/<bucket>/<identifier>/<name>` of the very asset it belongs to (no absolute path, no `..`, no other bucket or identifier) and returns an `OriginalFile`, which can only be built that way. Before any read, `OriginalFile::check` starts from the library folder and the identifier of the asset (never from the end of a path it was given) and looks, without following links, at `files`, the bucket folder, the folder of the asset and the file itself: all must be plain folders and a plain file, and `OriginalFile::open` then compares what it opened with what it looked at, so a pipe never blocks Pigoune and a link, in the file or in a parent folder, is refused. A record that fails this is refused with a message that names the entry, the record is never changed or deleted, and there is no fallback to another file; the health check reports it as missing, and only the user can remove it. The upgrades from older formats read the flat historical form `files/<identifier>/<name>` too, and nothing else. The folders of an original are looked at once per read, and the image loader that draws a thumbnail opens the path itself, so a swap between the check and that open is not excluded. A hard link to an original keeps working, because deleting an original only removes its name. The root of the library may still be a link.
- When a library is opened, before anything is migrated or written, its own files are looked at without following links. `library.db` must be a plain file with a single name: a link is refused, and so is a file that has several hard links, because writing to it would also change the other names (for instance the database of another library); a backup made with hard links has to be copied into independent files first, and a copy made with `cp -a` or a reflink opens normally. Its `-journal`, `-wal` and `-shm` companions must be plain files (an ordinary journal left by a crash is accepted and recovered by SQLite as before), `files` must be a plain folder and no entry directly in it, the bucket folders, may be a link of any kind; the folders of each asset are looked at when one of its files is used. A refusal names the entry, changes nothing and keeps the library in the recent list, and the user can put the real folder back in place of the link (or mount the other disk there), then open the library again. A library whose `files` folder was moved elsewhere and replaced by a link is therefore refused until it is put back. The root of the library may still be a link.
- Everything that writes, moves or removes under `files` follows the same rule. An unfinished import is recognized only by the exact name `.<identifier>.partial` (not by any name that starts with a dot and ends with `.partial`) and only when it is a plain folder; the legacy folders `files/<identifier>` are moved into their bucket only when they are plain folders; the folder of an asset is looked at (`files`, its bucket, itself) before it is created, filled, replaced or removed; and every removal (an import that is abandoned, unfinished imports, deleting an asset for good, the cleanup after a record is removed) deletes plain files and empty folders only and leaves a link or any other kind of item where it is, so a folder that holds one stays in place. Replacing an original refuses a temporary file or a destination that is a link instead of removing or replacing it. Nothing here removes a link or a record on its own: the user decides.
- `<xx>` is a bucket named after the last two hexadecimal digits of the asset UUID, so that no
  folder holds more than a small share of the assets. These digits are random, unlike the
  beginning of a UUIDv7, which encodes the creation time.
- The database is identified by `PRAGMA application_id` and versioned by `PRAGMA
  user_version`. Migrations are listed in `crates/pigoune-core/src/library/schema.rs`: SQL
  files from `migrations/`, or a Rust step when existing files must be read again (format 2
  looks for animated PNG and WebP among assets imported earlier). Format 3 records the bucketed
  paths, then moves the folders and thumbnails into their buckets; every opening finishes moves
  left behind by an interruption. Format 4 adds the `smart_collections` table. Format 5 adds
  the icon and color of each collection, stored as plain names (`heart`, `pink`) that the
  app turns into an icon and accent color, falling back to the gray folder for a name it
  does not know. The first versions stored names of GNOME icons (`emote-love`); the app keeps
  that list of old names forever and shows the matching Phosphor icon, so no library needs
  to be converted. Format 6 adds the main colors of each asset and the colors of each smart
  collection. `dominant_colors` in the core sorts the visible pixels of a thumbnail into
  thirteen color families and keeps the average color of each; format 7 analyzes every asset
  again to record these averages, and lets a smart collection save a custom color, matched
  when it is close to an average as the eye sees it (OKLab distance). The app analyzes assets
  with no colors yet in the background, one asset at a time, starting two seconds after a library
  opens and after each import. `analysis_pace` gives the turns: at full speed while the app is not
  used, and otherwise with a rest three times as long as the work, never in the middle of a gesture
  nor before the thumbnails on screen (it waits for them five seconds at most); images over 32 megapixels or 64 MB wait until the app is not
  used. `finished_analyses` holds the results not recorded yet, which are recorded when the library
  closes, and a library change stops a pass in progress. `analysis_progress` follows a running pass every two seconds and gives one count to both progress bars, above the trash in the sidebar and in Manage Library; the core counts again only when the library has changed. Format 8 lets a smart collection save shapes (landscape, portrait, square) and
  "fits my screen", and turns every older smart collection into a search of the whole library
  (one limited to Favorites keeps "favorites only"); the screen size itself is never saved: the app gives the library the size
  of the monitor showing its window, in real pixels, and refreshes when it changes. Format 9
  gives each tag an optional parent: tags form a tree, a name is unique among siblings only, and
  opening a tag also shows the assets of its sub-tags; existing tags become top-level tags. Format 10
  adds a visual fingerprint of 64 bits to each asset, used to find look-alike assets; `visual_hash` in
  the core computes it from the pixels of a thumbnail (plain background and transparent margins
  ignored, then a 9 by 8 grid of brightness steps), and two assets are close when few bits differ.
  Format 11 added a detailed signature of 16 by 16 colored cells (format 12 moves it out of the assets table into `cache/visual-details.db`, a derived file attached to the database connection: it keeps the main database small, is left out of the main integrity check but has its own check when the library opens, is made again if it is damaged, never blocks a deletion, and is computed again on demand if it is lost) to each asset, computed for a new asset in the background pass and, for an asset that only has a hash, once when a duplicate search needs it (candidates only, with a progress bar); the hash only proposes candidates, and two assets are offered as possible duplicates only when the hash, the proportions and the detailed signatures all agree, in groups where every pair agrees. Assets are only ever moved to the trash from an explicit, confirmed selection that the core checks again at that moment. Format 12 also keeps what the user ignored as actions, kept in the main database because they are decisions, not a cache: `ignored_duplicate_actions` (a group or one asset, with its date) and `ignored_duplicate_members` (the assets of the action, with a cascading delete and a `kept_apart` flag for the look-alikes the action keeps away from the group). Ignoring a group lists only the assets of that group, and keeps them apart from the rest of the cluster of assets that still look alike (those other assets are flagged `kept_apart`, stay out of the entry, and are still grouped among themselves); ignoring one asset keeps it apart from that whole cluster. A group action stays (and stays listed) while at least one of its assets exists and either a second one remains or it still keeps other assets apart; it is forgotten only when nothing is left to hide. A pair is ignored when one action covers it, so showing one action again never touches another. Ignoring and showing again go through the history as `Change::Duplicate`, the grouping treats an ignored pair as a pair that does not match, the list of ignored duplicates has one entry per action, and a confirmed removal is refused for an ignored pair. Format 13 adds `asset_annotations` for annotated images: an asset is never changed by being annotated; it keeps its own file, name, hash and metadata, and the table holds the annotation document attached to the same record (versioned JSON, described by `annotations.rs`: an optional crop, an optional dressing and a list of objects whose order is the layer order, each object being a tool kind with its geometry and its options, plus a name, a hidden flag and a locked flag; an object of a tool this version does not know, and any field it does not know, are kept and written back untouched, so a newer version's annotations are never destroyed by an older one (one exception: up to 4.3.3, saving again an image that has a dressing but no annotation and no crop removes the dressing; the original is untouched) and a dressing this version cannot read is kept until the user gives the image another one, while a document of a newer version is refused with a clear message and the image stays usable) and the date of the last change. Saving annotations is one transaction on that row; an empty document removes it. The picture shown in the grid, the preview and the details, and the flattened PNG used by every export, are derived from the file and the document by one renderer in the app (`annotated_files.rs`) and cached under `cache/annotated/` with a key made from the file hash, the document and a renderer version, so a changed document or file can never show an old picture; thumbnails of annotated assets are drawn directly at thumbnail size. Copying, dragging, opening and exporting an annotated asset give the flattened PNG and never the original; exporting a whole library gives every original and, next to each annotated one, a flattened copy. The same migration also reads again the orientation of JPEG, TIFF, WebP and PNG files (EXIF, `eXIf`) and swaps the stored width and height of the pictures turned by a quarter turn, only when the stored sides are exactly the swapped sides of the file, ignoring missing, unreadable or inconsistent files; AVIF and HEIC sizes already follow their rotation property. Format 14 adds a `skip_duplicates` flag to each collection (off by default, set from the collection menu and undoable like any other collection change): the search for possible duplicates leaves out an asset whose collections are all skipped, a collection counting as skipped when it or one of its ancestors is, while an asset in no collection, or in at least one collection that is not skipped, is still compared. The setting only concerns the duplicates tab: the similar assets of one asset and the exact duplicates found at import are unchanged.
  Format 15 adds the PSD format to the formats an asset can have, with no change to the tables: an older version cannot name that format and would fail to load the assets, so the library is moved to format 15 and older versions refuse it with a clear message instead. PSD files are read by `media/psd.rs`, a small reader of the merged image of a Photoshop file (raw, run-length or ZIP data, the ZIP data being one stream or one stream per channel; bitmap, gray, indexed, RGB and CMYK; 8 and 16 bits). It reads through `Read` and `Seek` and jumps over the layers, whose length is known, because the merged image is at the end of the file, so a large layered file is never loaded whole. It reads the Version Info image resource to know whether the file holds a real merged image (Maximize Compatibility), and treats the first extra channel as transparency only when the layer count is negative or a merged-transparency block (`Mtrn`, `Mt16`, `Mt32`) is present, as the specification says; such a merged image is stored over white, which the reader takes out again. It never panics on a damaged file, refuses what it does not read (32 bits, PSB, Lab, more than 64 million pixels) and never fails the import of a file that is merely unreadable; the app draws it in `thumbnails.rs` for thumbnails, previews, conversion, wallpapers and the clipboard, and the preview banner names the problem (`photoshop_problem`).
  Format 16 adds the Krita and OpenRaster formats the same way (no change to the tables). These two are ZIP archives that carry a merged image: `media/layered.rs` recognizes them by their first entry, `mimetype`, stored and equal to `application/x-krita` or `image/openraster`, reads the size from `maindoc.xml` or `stack.xml` (or from the merged image), and extracts `mergedimage.png`, falling back to `preview.png` or `Thumbnails/thumbnail.png`, through the bounded ZIP reader of `media/archive.rs`, which reads one entry from the end of the file without loading the archive. The app hands that PNG to `glycin` from memory (`source_loader` in `thumbnails.rs`, as `load_icon_size` does for icons), so decoding stays in the sandbox.
  The same format 16 covers macOS icons and compressed SVG. `media/icns.rs` walks the entries of an ICNS file by seeking, maps the known entry types to their side in pixels (listed like the sizes of an ICO), and extracts the largest entry that starts like a PNG or a JPEG 2000 image, both of which the image decoder reads; the old entries (`is32`, `il32`, `ih32`, `it32`, run-length RGB planes with their `*8mk` alpha mask, up to 128 pixels) are decoded when no larger modern image exists and encoded again as a PNG by a small encoder, so the rest of the code sees an ordinary image; both decoders were compared pixel by pixel with another reader on a real file. `icon_picture_of_size` gives the preview the picture of one chosen size, for an ICO as for an ICNS: a PNG first, then the small images packed with their transparency (`ic04`, `ic05`), then the old entries, and a JPEG 2000 image only when nothing else has that size. The image decoder refuses a Windows icon whose chosen picture is a PNG without an 8-bit alpha channel; `media/ico.rs` then makes the same choice among the entries and hands that PNG over directly, for the import check, the thumbnails, the preview and each size, while every other icon is still read as a whole by the decoder. `media/svgz.rs` recognizes a gzip stream whose first bytes inflate to markup, inflates it with the same bounded `miniz_oxide` call (size limit of an SVG, CRC and length checked) and reuses the SVG reader of `media/svg.rs`; the image decoder draws the file itself, and `AssetFormat::is_vector` makes a compressed SVG sharp like an SVG at every zoom.
  The same format 16 also covers five texture and render formats that the image decoder already draws. DDS, QOI, OpenEXR and Radiance HDR have signatures that `media/format.rs` checks completely (the DDS header size, the QOI channels and color space, the Radiance `#?RADIANCE` or `#?RGBE` line) and the sizes come from `imagesize`. TGA has no signature, so `media/tga.rs` only accepts a header that is plausible in every field (type, color map, depth, reserved bits, sizes) together with the TGA 2.0 footer, or the extension `.tga` and a file long enough for its pixels; the test throws 2000 random buffers at it. The files are given to the decoder as they are, and one it cannot read (an uncompressed DDS) is refused at import by the usual decoding check.
  Format 17 adds GIMP (`xcf`), PDF, EPS and Illustrator (`ai`) files, again with no change to the tables. `media/xcf.rs` reads the structure of an XCF file (header, layer properties, groups through the item path, masks, tiles stored raw, run-length or zlib, every sample precision) one layer or one band of rows at a time and never panics on a damaged file. `media/xcf_composite.rs` draws the layers in bands of rows so that memory stays bounded, and `media/xcf_blend.rs` holds the blend functions; each layer is blended in the blend space, composite space and composite mode that GIMP itself records in the file (negative values mean "automatic, resolved as"). The result was compared pixel by pixel with PNG exports made by GIMP 3.2.8 for every blend mode and a range of scenes (`tests/fixtures/gimp-composed`), and agrees within one level of 255; modes that are not reproduced set `GimpRender::approximate`, which the preview shows as a banner. `media/pages.rs` recognizes PDF, encapsulated PostScript and Illustrator files by their content (an Illustrator file is a PDF with Illustrator private data, or old PostScript made by Illustrator) and reads the size of the first page and the page count by scanning the file, compressed object streams included, without running any program. `page_renderer.rs` in the application draws the first page with the bundled Ghostscript (see "Bundled programs").
  Format 18 adds two nullable columns to `assets`, `file_created_at_unix_ms` and `file_modified_at_unix_ms`, which `file_dates.rs` fills at import from the source file (the modification time, and the birth time when the file system gives one). Assets imported before the format keep them empty, since their original dates were not kept, and replacing or re-importing the same content leaves the dates alone. The migration checks `pragma_table_info` first, so an interrupted or repeated run is harmless. Versions 3.x refuse a library of format 18, because `oldest_compatible_version(18)` is 4.0.
  Format 19 adds the order a user gives to one collection and lets a smart collection save every filter. `collection_orders` holds one position per asset and collection, apart from `asset_collections` because the assets of the sub-collections are ordered too; `collections.hand_ordered` says whether that order is in use, so leaving it does not lose it. `asset_order.rs` reads it back with the assets it does not know yet at the end, oldest first, and each move is a `CollectionCommand::ArrangeAssets`, undoable like the others. `smart_collections.criteria` is a list of words written and read by `smart_criteria.rs` (`untagged`, `added-30-days`, `within:` and the identifier of a collection). A new filter only needs a new word there, not a new format: a version that does not know a word keeps it, shows no asset and says why, instead of showing too many. A smart collection whose collection is in the trash or deleted does the same.
  A library created by a newer version of Pigoune is refused with a clear message.
- SQLite runs with `journal_mode=DELETE` and `synchronous=FULL`: a library is a single file at
  rest and survives power failures.
- Nothing deleted can be read again in the library: `secure_delete` overwrites what leaves
  `library.db`, and emptying the trash, by hand or after thirty days, also compacts the file, which
  removes what an older version left in it.
- A write cut short by a crash or a power cut leaves a journal, which SQLite undoes at the next opening
  after asking whether another program is still writing. The document portal of Flatpak answers that
  question with an input/output error, even while another program does write, and its locks do not tell
  two programs apart. So a library outside the sandbox is never repaired silently: `Library::open`
  reports `InterruptedWrite`, and the window asks the user first. `interrupted_write.rs` remembers what
  the databases and their journals looked like when the question was asked, and
  `Library::open_after_repair` refuses to touch anything unless all of them stayed exactly the same for
  three seconds at least. The repair opens the database once with SQLite's `unix-excl` file system,
  which takes a lock instead of asking. The search provider cannot ask: `Library::open_without_repair`
  opens a library whose own database is sound when only `visual-details.db` was being written, and
  keeps what that file holds in memory.
- What the interface needs to know about a selection is read in one query for all of it
  (`tags_held_by`, `collections_held_by`, `assets_among`, `names_exposing_masks`,
  `annotation_renders_among`), never one query per image: every query makes SQLite look for a journal
  again, which is slow through the document portal.
- A library is locked while it is open, so that two windows cannot write to it at once.
- The trash is a state in the database: files stay in place until the trash is emptied, which
  makes restoring exact. Emptying it removes the records at once, then deletes the files in the
  background (`DiscardedFiles`). `deletion.rs` keeps count of the deletions under way: the program
  only ends after them, unless nothing moves for ten seconds, and so does the health check, which
  would otherwise report the files still to be deleted. A deletion shares the lock of its library, so another program waits for it, while
  this one may open the library again.
- Dates are stored as Unix timestamps in milliseconds.

## Importing

1. The format is detected from the content, never from the file extension. SVG files are
   parsed without running scripts or loading external resources.
2. The original is fingerprinted. A file already in the library is never copied twice: it is
   reported, added to the target collection or restored from the trash.
3. New images are fully decoded by glycin before they are accepted, so damaged files are
   listed instead of imported. Up to four images are decoded at once, fewer when they are very
   large; the files are still stored one by one, in their order. Images decoded together share one
   decoder process, so those it refuses are checked again one by one before being reported.
4. The file is copied into a hidden `files/.<uuid>.partial/` folder and fingerprinted again.
5. Records are written in batches of about one second. Each batch moves its copies to their
   final folder and commits in one go. Leftover `.partial` folders are removed when a library
   is opened. A power cut at the very moment a batch is committed can leave a finished copy
   without a record: it is never deleted automatically, it is listed under "Unregistered Files"
   in the library health check, where it can be added back.

Importing a folder recreates its tree as nested collections.

## User interface notes

- **Grid layout.** GTK stretches the grid columns to fill the visible width. Each thumbnail sits
  in a square space whose height follows the width it is given (`square_space.rs`), so frames
  stay square and evenly spaced. Sizing happens during layout, never one frame late, which keeps
  resizing free of flicker.
- **List view.** `PigouneAssetGrid` stays the single facade: the grid and the list (`asset_list.rs`,
  a `GtkColumnView` built the first time it is shown) share one sorted, selectable model and one
  thumbnail cache, and a `view-mode` setting picks the page of an inner stack. Rows reuse the
  behaviors of the tiles (`asset_grid/list_behaviour.rs`, `list_cell.rs`). The columns are
  described by data (`list_layout.rs`: identifier, visibility, width; `list_columns.rs`: the cells)
  and hidden columns create no cells, so they cost nothing. Tags and Collections are not part of
  the asset record: `Library::relations_of` answers for a batch of assets in a few queries, and
  `list_relations.rs` asks for the rows on screen when the interface is idle and forgets rows that
  scrolled away. The footer (`list_footer.rs`) counts what is shown and selected.
- **Mosaic view.** A third page of the same inner stack. `mosaic_layout.rs` is pure arithmetic: it packs
  the thumbnails, with their real aspect ratios, into justified rows of a wanted height and a gap, and
  answers which rows are visible. `mosaic_view.rs` is a scrolling widget that places only the tiles
  of the visible rows (plus a few rows of margin) and recycles them from a pool, so that a very large
  library costs no more than a small one; it shares the selection model of the grid and the list, and
  `asset_grid/mosaic_panel.rs` gives it the behaviors of the other views (preview, rename, delete,
  context menu, drag and drop, rectangle selection, keyboard). The row height and the gap come from the
  `mosaic-size` and `mosaic-spacing` settings, and a change relays the rows out at once.
- **Row density and sizes.** The thumbnail sizes of the list and the mosaic and the row density of the
  list are set in the Display preferences, not in the header bar. The density is a CSS class on the
  column view (`density-compact`, `density-comfortable`); `list_look.rs` holds the sizes shared by the
  views.
- **Tag pills.** The Tags column draws small pills with its own widget (`list_pills.rs`): it measures
  and allocates its children itself, keeps the pills that fit, and ends with a "+N" label and a tooltip
  holding the full list when some do not.
- **Grid performance.** The grid adapts its maximum number of columns to its visible width.
  GTK keeps widgets for a number of rows times the maximum column count, and accessibility
  updates scale badly with many widgets, so a fixed high maximum makes large libraries slow.
- **Sorting** happens in the application rather than the core, to compare names the way Files
  does in the user's language. `asset_sort.rs` orders by every criterion of the list, including the
  tags and collections, whose relations are loaded for all the assets first (the way the rows on
  screen are), with the assets that have none always last. The order given by hand to a collection
  comes from the core and replaces the criterion while that collection is shown: `hand_order.rs`
  holds the sort actions of the window, and `asset_grid/hand_order.rs` the drop between two
  thumbnails, the same for the three views.
- **Backup and restore.** `PigouneBackupDialog` and `PigouneRestoreDialog` are single windows with
  settings, progress, done and failed pages, sharing `backup_progress.rs`. The work runs on a
  worker thread, can be cancelled, and the main window refuses to close while it runs. The archive
  is a plain ZIP of the library folder without the cache, written to a hidden `.partial` file and
  renamed at the end; the database is copied consistently with `VACUUM INTO`.
- **Highlights** such as the "found it" glow are driven frame by frame with tick callbacks and
  plain CSS classes, so they also work when system animations are turned off.
- **Adaptive layout.** The header above the grid first drops the thumbnail slider and shortens the search scope; a test checks that it fits beside the panels at the narrowest width of every breakpoint, with the longest scope and all the window buttons. Breakpoints collapse the details panel, then the sidebar, on narrow
  windows.
- **Search field width.** `search_space.rs` holds the search field and the Filters button and
  shares the room it is given during layout: two thirds of the spare width go to the field, up
  to a maximum, and the rest stays empty so that the window can still be dragged by its header.
  Sizing during layout, like `square_space.rs`, avoids any flicker while resizing.

## Website

`website/` holds the presentation website, published on GitHub Pages by
`.github/workflows/website.yml`. `website/build.sh` assembles it with the icon and the
screenshots from `data/`, so they are never duplicated; the screenshots are converted to WebP
to keep the pages light, and the first one is kept as a PNG for link previews.
Only three images are kept in `website/` itself: `wallpaper-desktop.png`, the virtual screen cut
out of the wallpaper screenshot, and `film-en.webp` and `film-fr.webp`, shown before the launch
film is played.

The same workflow publishes the signed Flatpak repository under `repo/`, rebuilt each time by
`website/flatpak-repo.sh` from the package of the latest release, so it only holds that
version. `pigoune.flatpakref` installs Pigoune from it and `pigoune.flatpakrepo` adds it as a
remote. Release packages also point to this repository, so new installations update
themselves. The workflow also publishes the signed APT repository under `apt/` and the signed RPM
repository under `rpm/` (`website/apt-repo.sh`, `website/rpm-repo.sh`, key in
`website/pigoune-packages.asc`), so the DEB and RPM packages can be updated like the rest of the system.
See [RELEASING.md](RELEASING.md). The scripts only add comfort (`script.js`
enlarges the screenshots and runs the carousel and the play button of the film, `language.js` opens
the French page for French-speaking visitors): every page works without them, and animations are
turned off for visitors who ask for reduced motion.

## Translations

User interface strings are written in American English and extracted with gettext. See
[po/README.md](po/README.md) to add or update a translation.
