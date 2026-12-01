# Ledger interface prototype

A clickable, static mock-up of Ledger as it should look once the roadmap (`docs/ROADMAP.md`, Phases 7-17) is done. No backend: numbers are made up and calculated in the page's own script; nothing is saved or exported.

- Open `index.html` in a browser. Help > About this prototype lists what to try.
- Purple tags name the roadmap session that builds each part (toggle "Show roadmap sessions"). Orange "Proposed" tags mark the owner's 2026-11-30 asks that are not in the roadmap yet: HTML template import, Markdown export, Markdown-shaped PDF text.
- Published copy: https://claude.ai/artifact/NLfYnucctSYhy3aFjgm39x
- Ribbon variant (default page only, Office-style tabs): `ribbon.html`, published at https://claude.ai/artifact/LVEub1PaFT41L9vaXb3kYw. It also shows the Data view (P11-S9, P11-S10, P12-S7): sheet tabs under the page for every data table, each with its linked Excel/CSV source, Refresh and a Show in print switch; tables kept out of print are marked "Not printed" on the page. Its source `ledger-ribbon.html` is the first prototype with the menu bar and toolbar swapped for a ribbon; wrap it the same way.

`ledger-prototype.html` is the source (published as the artifact, which adds its own page skeleton). `index.html` wraps it for opening locally:

```
cd docs/prototype && { printf '<!doctype html>\n<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"></head><body style="margin:0">\n'; cat ledger-prototype.html; printf '\n</body></html>\n'; } > index.html
```

Layout, menus and panel placement are design guesses, not decisions.
