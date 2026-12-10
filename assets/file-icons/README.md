# Tinta Texto document icons

File-type icons for the documents the app opens (Word, OpenDocument, RTF, Markdown and text files). A
solid page in the app colour, the extension in large letters and the app's azulejo tile overlapping the
lower-right corner. Templates have a second sheet behind the page, macro-enabled files a round "M".

- `<ext>.ico`: Windows. Installed as `icons\<ext>.ico`; the ProgID's `DefaultIcon` points at it, and so
  does `HKMU\Software\Classes\SystemFileAssociations\.<ext>\DefaultIcon`, which Explorer uses only when
  no program is the extension's default (for example after the previous default app is uninstalled).
- `<ext>.svg`: Linux. Installed into `hicolor/scalable/mimetypes/` under the MIME type's icon name
  (`packaging/linux/mime-icons.txt`), a fallback behind a theme's own icon.
- `<ext>.icns`: macOS. Copied into the bundle's `Resources`; `CFBundleTypeIconFile` names it.

**Provenance:** original artwork for Tinta Office, drawn in code by
[`packaging/file-icons.py`](../../packaging/file-icons.py) from the tile in
[`packaging/tinta-icons.py`](../../packaging/tinta-icons.py); no third-party material.
Licence: `MIT OR Apache-2.0`, like the repo. Regenerate with `python3 packaging/file-icons.py texto`.
