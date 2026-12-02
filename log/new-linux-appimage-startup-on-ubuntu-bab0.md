Fnew-linux-appimage-startup-on-ubuntu-bab0 Linux AppImage startup on Ubuntu 22.04 (2026-12-02, Codex).

- Reproduced the catalog failure on Ubuntu 22.04 x86_64 under Xvfb (`v0.1.1` release engine 381f39d9, glibc 2.35). The weak GLIBC_2.39 reference did not stop the loader. winit panicked on the missing `libxkbcommon-x11.so.0`.
- Staged the two missing Jammy libraries and tried the released engine again without network or GRID data. It created a window and then exited because neither the loading screen nor the event menu could build without the original files.
- Bundle the three XKB runtime libraries and their notices in the AppImage. Check that the engine and these libraries require at most glibc 2.35. Keep the tarball layout and rename the AppImage to follow the catalog's naming convention.
- Use the engine's bundled font to show installation instructions when Linux menu startup cannot discover GRID. Add a Jammy build and offline first launch check without GRID files or host `libxkbcommon-x11`. No change to a released Linux asset or the catalog PR until that check passes.
