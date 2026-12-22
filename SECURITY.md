# Security policy

## Reporting a vulnerability

Please do not report security issues in public issues.

Report them privately through [GitHub's private vulnerability reporting](https://github.com/Gor3pig/Pigoune/security/advisories/new). Describe the problem, the affected version and, if possible, how to reproduce it. You will get an answer as soon as possible, and the fix will be credited to you unless you prefer otherwise.

## Supported versions

Security fixes are released for the latest version of Pigoune only. Please make sure the problem still happens with the [latest release](https://github.com/Gor3pig/Pigoune/releases/latest) before reporting it.

## Scope

Pigoune works fully offline and only reads the files you import or open. Reports about how it handles untrusted files (crafted images, damaged libraries) are especially welcome.

When the search for the text in images is turned on (it is off by default), the images are read on the computer by [Tesseract](https://github.com/tesseract-ocr/tesseract), which Pigoune runs as a separate, time-limited program. Nothing is sent over the network. The text is kept in the `cache` folder of the library, in `visual-details.db`, and is erased from that file when the option is turned off (about ten seconds later for the open library, and the next time they are opened for the others). While the option is on, treat a copy of that folder like the images themselves. Text that can still be found after it was blurred, covered or cropped out of an image is a bug worth reporting.
