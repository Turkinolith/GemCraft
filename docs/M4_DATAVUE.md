# DataVue collections

Choose File > DataVue collection, select the absolute folder containing DLIST.DBF, then Load collection. Search terms match code, title, source filename and available metadata. Select a result and Open in import review. Unsaved-work protection and the normal source-plane/gear compatibility review still apply. Remember this collection folder stores only its path in portable preferences. No collection files are written, no relationships are guessed, and no installation or internet access is required.

The browser reads standard DBF field descriptors where available and the fixed DataVue record layout. It scans the folder's STO directories and links ASC members by source filename/code. Ambiguous matches, index-only records, placeholder libraries and missing designs remain listed with Open disabled. Source metadata is shown when the DBF exposes named fields. Fixed-layout fallback guarantees code/title/source filename only; unsupported legacy character sets may display imperfectly.

Bounds: 64 MiB index, 100,000 records, 32 libraries, 512 MiB per library, 100,000 ASC directory members, 65,535 bytes per member and 4,096 folder entries. Malformed directories generate a visible note. Libraries must be in the selected folder; compressed or otherwise unsupported payloads fail import without replacing the current design. THB/WMF thumbnails are not decoded.

GemCad's original manual documents local DLIST.DBF search and index-only collections: https://gemcad.com/downloads/gemcadman.pdf

Synthetic independent fixtures verify DBF/STO lookup, bounds and ASC import. No authentic DataVue collection is bundled or available for acceptance testing. Real-world payload/encoding variants and all reference filter categories remain M5 review gaps; this is a bounded first implementation, not a claim of complete collection interoperability.
