# In-app update

Design and behaviour of the player build's update check and install (backlog row 131, owner
priority high; owner idea of F904). Code: `crates/grid-app/src/update.rs`. The check reads only
DRIG's own GitHub releases and never downloads or ships GRID files.

## 1. Rules

| Rule | How |
|---|---|
| Ask first | The first menu start of a player build asks once (on the main menu, or on Race Day when it opens first): "Check for new DRIG versions?" Yes saves `[update] check = on`, No saves `off`, Back asks again next start. Nothing goes over the network before a Yes. |
| Only DRIG's releases | One fixed URL, `https://api.github.com/repos/PipeKnight/drig-race-driver/releases/latest` (drafts and pre-releases are never "latest"). Download URLs must start with `https://github.com/PipeKnight/drig-race-driver/releases/download/v<version>/`; anything else is refused. |
| Anonymous | No account, no id, no settings or logs sent. GitHub sees the IP address and the `User-Agent: DRIG/<version>` header, as for a manual download. |
| Rare and quiet | At most once a day (`[update] last_check`, Unix seconds), one request, 10 s timeout, in a background thread. Offline, a refused request or a bad answer only logs one `update_check` line; the menu stays as it is. |
| Off under launchers and in tests | Never with `RECOMPLAUNCHER=1` (the launcher updates the game itself, docs/RECOMPLAUNCHER.md), never during `GRID_MENU_AUTO` smoke runs or in the menu a quick start (`--race`, `--track`) opens first (menus later in the same run can), never on Android. Developer builds default to `off` and never ask; `[update] check = on` turns it on for a test. |
| Only newer | Offered only when the release's `vX.Y.Z` tag is strictly newer than the running version. No downgrades. |
| Verified | The new file's SHA-256 must match its line in the release's `SHA256SUMS.txt` and GitHub's own asset digest when the API gives one. With a release key built in (section 4), `SHA256SUMS.txt.minisig` must also verify. A mismatch deletes the download. |
| Safe swap | The running file is renamed, the new one moved into place, the new program must report healthy within 60 s, otherwise the old one comes back (section 3). |
| Player's choice | Nothing installs without the player selecting it in the menu. |

## 2. What each package can do

| Package | Check | Install in place |
|---|---|---|
| Windows exe `DRIG-vX-windows-x86_64.exe` | yes | yes, the exe itself |
| Windows zip (RecompLauncher) | no: `RECOMPLAUNCHER=1` | the launcher |
| Linux AppImage | yes | yes, the `.AppImage` file named by `$APPIMAGE` |
| Linux tar.gz | yes | no: the menu shows the version and opens the release page |
| macOS DMG | yes | no: link only (an app bundle swap needs signing work; later) |
| Android APK | no | no (installing APKs needs a separate permission; later) |
| Developer build | only with `check = on` | no: link only (the owner builds from source) |

When the program's folder is not writable (for example under `Program Files`), the row offers the
release page instead of the install.

The AppImage is named `DRIG-vX-x86_64.AppImage` after v0.1.2 (the AppImage catalog warns on
`linux` in the name; PR #94). v0.1.0 to v0.1.2 look for `DRIG-vX-linux-x86_64.AppImage`, do not
find it in a later release and fall back to the release-page link, as for the tarball: those
players download the next AppImage by hand once, and its updater finds later releases again.

## 3. Flow

1. Menu start, `check = on`, last check over 24 h ago: a thread runs the system `curl`
   (`%SystemRoot%\System32\curl.exe` on Windows, never a `curl` from the game folder or `PATH`;
   `/usr/bin/curl` or `PATH` elsewhere) with `--proto =https --proto-redir =https --tlsv1.2`. The
   JSON is parsed with serde_json: `tag_name`, and for each asset `name`, `size`,
   `browser_download_url`, `digest`.
2. A newer version shows a first menu row **Update: DRIG X.Y.Z available**. Select on it:
   - installable: downloads to `<exe>.download` beside the program (same volume, so the later move
     is a rename; this also proves the folder is writable). The row shows the percentage.
     `SHA256SUMS.txt` (and the `.minisig`) are read into memory, never written;
   - not installable: opens the release page in the browser (fixed URL from the tag).
3. Verified: the row reads **Update: restart to install X.Y.Z**. Select leaves the menu with exit
   code 23 (`update::RESTART`), the host returns it to `main`, and `update::after_exit` swaps:
   - rename `<exe>` to `<exe>.old` (Windows allows renaming a running exe);
   - rename `<exe>.download` to `<exe>` (Linux: also `chmod 755`);
   - start `<exe>` with the same arguments and `DRIG_UPDATE_HEALTH=<file>`, where the file is
     `drig-update-health-<pid>` in the system temp folder;
   - the new program writes that file 0.25 s after its first menu is up (it is past settings,
     game data, window and GPU set-up); the old process waits up to 60 s for it;
   - no file in time, or the new process exited first: kill it, rename `<exe>` to
     `<exe>.failed`, `<exe>.old` back to `<exe>`, start the old program again; its menu shows
     **Update: X.Y.Z failed to start, kept A.B.C** and the attempt is logged;
   - healthy: the old process exits; the next start deletes `<exe>.old`, `<exe>.failed` and a
     stale `<exe>.download`.

On Windows the updater replaces the executable only. Existing `nvngx_dlss.dll`
and `DLSS-LICENSE.txt` files stay in place. To add the runtime to a standalone
installation or update the runtime itself, extract the Windows ZIP.

The updated program keeps the old file name (for example `DRIG-v0.1.1-windows-x86_64.exe` now holds
0.1.2), so shortcuts and launcher entries keep working; the version shows in the menu and the log.
4. Any error in the swap before the new program starts puts the old file back first.

The swap moves at most two files beside the program and writes no extra file in the data folder
(the health file lives in the system temp folder and is removed by the old process). `settings.ini` keeps the
two `[update]` keys.

## 4. Signatures

`SHA256SUMS.txt` comes from the same GitHub release as the file, so the hash alone guards against
broken or cut downloads, not against a release published by someone who took over the GitHub
account. The same holds for a manual download from the release page. For that, the owner can
create a minisign key once (minisign 0.12, official release); the public key is built into
`update::RELEASE_KEY`, and the release then carries `SHA256SUMS.txt.minisig` made with
`minisign -Sm SHA256SUMS.txt`. A build with a key refuses any release without a valid signature.
Verification uses the `minisign-verify` crate (pure Rust, no dependencies). The private key and
its password stay with the owner; no session or script handles them.

Status (2026-12-01): no key exists yet, so builds verify the SHA-256 only. Owner action in
docs/OWNER_QUEUE.md (Q5).

## 5. Settings

| Key | Values |
|---|---|
| `[update] check` | `ask` (player default), `on`, `off` (developer default) |
| `[update] last_check` | Unix seconds of the last finished request, written by the program |

## 6. Log lines

`update_check result=newer|current|skipped|failed version=… latest=… installable=…`,
`update_check asked answer=on|off`, `update_download version=… result=verified|<reason>`,
`update_page url=… ok=…`, `update_swap step=start|done|rollback|restart_old|rolled_back|cleanup`,
`update_health ok=…`; the menu adds `drive_event_menu event=update_prompt|update_restart`. They go
to the run log like every line.

## 7. Not done / owner checks

- Windows: an end-to-end install from one published release to the next needs two releases with
  this code; the first one to carry it is the next version after 0.1.1. The swap itself is
  covered by unit tests on temporary files (F1091); no run of two real builds yet.
- Linux AppImage install: tests only (no real Linux machine, row 135).
- macOS, Android, RecompLauncher: no install by design (section 2).
