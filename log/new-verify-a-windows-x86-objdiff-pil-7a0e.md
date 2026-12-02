Fnew-verify-a-windows-x86-objdiff-pil-7a0e Verify a Windows x86 objdiff pilot on macOS (2026-12-02, Codex).

- Verified objdiff 3.8.3 on Apple Silicon using 32-bit Windows COFF objects. The exact fixture yielded 1/1 matching functions and the changed fixture yielded 0/1 despite 99.75% fuzzy similarity. Both results describe the synthetic fixture.
- Documented the private unpacked reference, relocatable x86 objects and per-unit comparison needed for the first GRID report. The installed PE is a different build from the unpacked reference.
