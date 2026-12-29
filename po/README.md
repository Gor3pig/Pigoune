# Translating Pigoune

Pigoune uses gettext. The source language is American English, and each translation lives in
a `<language>.po` file in this folder. Thank you for helping!

## Updating an existing translation

1. Refresh the template and the existing translations:

   ```sh
   meson setup _build
   meson compile -C _build pigoune-update-po
   ```

2. Open `po/<language>.po` in a translation editor such as
   [Translation Editor (Gtranslator)](https://flathub.org/apps/org.gnome.Gtranslator) or
   Poedit, and translate every empty or "fuzzy" entry.

3. Check your work:

   ```sh
   ./check.sh
   ```

## What to translate

French is translated completely: the interface, the application description shown by
software centers, the launcher and the settings descriptions. The other languages translate
**only the interface**, the entries that come from `crates/`. Leave the entries that come from
`data/` empty: `./check.sh` refuses them for any language other than French.

In French, write a non-breaking space inside « » and before `:`, `;`, `?` and `!`, so a line
break never separates them from the word. `./check.sh` checks these spaces and the
curly apostrophe (’), in the translation and in the French documents.

## Glossary of the annotation editor

Use one word for one idea, and name things by what the user sees.

| English | Meaning | Note |
|---|---|---|
| annotation | anything drawn on an image | the whole set is the "annotations" |
| layer | one annotation in the Layers panel | |
| blur or pixelation effect | what hides information | always named explicitly; never replace it by a vague word that could suggest a privacy guarantee |
| hide / show | visibility of a layer | only for visibility |
| lock / unlock | forbid changes to a layer | |
| annotated image / original image | the picture with its annotations / the untouched file | |
| save / export / copy | to the library / to a file / to the clipboard | |
| take a screenshot | the capture action | |
| line type | solid, dashed or dotted stroke | |
| backdrop | what surrounds the image: background, margin, rounded corners, shadow, frame and format | not the background alone, which is one of its settings |
| hand-drawn look | precise, sketchy or very sketchy | |

Translate these ideas naturally rather than word for word, and keep the same word for the same
idea everywhere in your language.

## Adding a new language

1. Create the file from the template, replacing `de` with your language code:

   ```sh
   meson setup _build
   meson compile -C _build pigoune-pot
   msginit --locale=de --input=po/pigoune.pot --output-file=po/de.po
   ```

2. Add the language code to `po/LINGUAS`, keeping the list in alphabetical order.

3. Translate the file, then run `./check.sh`.

4. To let people search the text of images in that language, add its Tesseract model to the
   `tessdata-best` module of `build-aux/io.github.gor3pig.Pigoune.json`, its code to
   `tesseract_language` in `crates/pigoune-core/src/ocr.rs` and to `IMAGE_TEXT_LANGUAGES` in
   `crates/pigoune-app/src/preferences_dialog.rs`. The other packages have their own lists:
   `text_languages` in `packaging/build-appimage.sh`, and the recommended Tesseract packages in
   `packaging/build-deb.sh` and `packaging/pigoune.spec`. If you are not sure about these, say so in
   your pull request.

The new language is then offered in **Preferences › General › Interface Language**, and
Pigoune uses it on its own for people whose system is in that language. If the language list
shows a code instead of the name of your language, add its name, written in your language,
to `NATIVE_NAMES` in `crates/pigoune-app/src/languages.rs`.

## Tips

- Keep placeholders such as `{name}` or `{count}` exactly as they are; only move them where
  your language needs them.
- Keep the mnemonic underscore (`_Open`) on a letter of the translated word.
- Follow the typography of your language (quotes, spaces before punctuation, ...), but use
  plain hyphens `-` rather than long dashes.
- Keep the six tab titles of **Manage Library** (Overview, Content, Storage, Health,
  Duplicates, Export) short, 14 characters at most, so that they fit in the window.
- To try your translation, choose your language in **Preferences › General › Interface
  Language** and restart Pigoune, or run it with `LANGUAGE=de cargo run -p pigoune-app`.
