# Project website

The project website at https://pipeknight.github.io/drig-race-driver/ (Russian at `/ru/`) is a small
static Hugo site in `site/`, deployed to GitHub Pages by `.github/workflows/pages.yml`. It presents
what the README says for players: banner, screenshot gallery, progress numbers, status, how to try
it, support (GitHub Sponsors), documentation links and legal notes. The owner's disclaimer stays
in the README only (owner, 2026-11-30).

## What it reads from the repository

| Site part | Source | How |
| --- | --- | --- |
| Banner and screenshots | `docs/assets/` | Hugo mount to `static/assets` |
| Progress tiles | `docs/progress/progress.json` | Hugo mount to `data/progress`, read by `site/layouts/_shortcodes/progress.html` |
| Progress pictures | `docs/progress/progress-*.svg`, `features-*.svg` (light and dark) | Hugo mount to `static/progress` |
| Gallery titles and notes | `site/data/screenshots.toml` | hand-written from the README table, English and Russian |
| Page text | `site/content/en/_index.md`, `site/content/ru/_index.md` | condensed from README.md |

The progress tiles are rendered from the JSON numbers on the site itself, not loaded from
shields.io, so the page makes no third-party requests. There is no analytics, no cookie and no
tracker. The theme (layout, CSS, light/dark toggle) is the same as the owner's personal site.

Links to repository files use the `doc` shortcode (`{{</* doc "docs/SETTINGS.md" */>}}`), which
points at the file on GitHub; relative Markdown links would break the commit hook's link check.

## When it rebuilds

`pages.yml` runs on pushes to `main` that change `site/**`, `docs/assets/**`,
`docs/progress/progress.json`, `docs/progress/*.svg` or the workflow itself, and on manual
dispatch. It installs Hugo 0.170.0 (sha256-checked), builds with `hugo build -s site` and deploys
`site/public`. It shares no concurrency group with `ci.yml` or the progress workflows.
`tools/prepush.ps1` classifies `site/*` as non-code (tier 0), like `.github/*`.

When the README changes what it tells players (status list, downloads, support, documentation
table), update both `_index.md` files to match. New screenshots need a row in
`site/data/screenshots.toml`.

## Local preview

```
hugo server -s site
```

Hugo 0.170.0 or newer (the mounts use the `files` filter). The output goes to `site/public/`,
which Git ignores.
