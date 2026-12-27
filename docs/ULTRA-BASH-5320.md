# ULTRA Bash 5.3.20-u1

- Exact GNU upstream 5.3 with the 20 official patches, all 21 signatures validated against the fingerprint on the maintainer's site: https://tiswww.case.edu/php/chet/bash/bashtop.html. UPKG source SHA is the canonical SHA256 manifest digest binding every source/patch, not a claim that a single archive has that hash. Source manifest and signatures recorded in evidence.
- Compiled offline in QEMU using ULTRA Make and the corrected ULTRA/PATCH 2.8.1 package; gcc/glibc/readline/ncurses are still transitional. Actual version 5.3.20.
- 13 upstream reference tests passed individually with bounded time. First full test harness stalled headlessly and was stopped; it is not a full-suite pass. 36 ULTRA scripts parsed with Bash -n; shell contract and native loadable basename executed correctly.
- All 164 original usr/ file paths covered. Five /etc config files deliberately excluded, SHA verified unchanged in disposable VM. Four additional documentation/license paths, 168 entries overall. New runtime NEEDED includes readline.so.8, history.so.8 (both readline package), ncursesw.so.6 and libc.so.6; exact versions pinned in isolated catalog. Old binary is not replaced.
- ULTRA PKG 0.5.1 accepts legitimate ASCII @ locale modifiers with original containment rules; 31 Rust tests and Clippy clean.
- 11,281,893 bytes, SHA 6d58618c7acb93ca40ee1b30e9324372c67e95c44bcd5fad8ea72875fe09f3d5. Index generation 5 contains eight authenticated lab candidates; Bash has separate plan with three exact borrowed dependencies. Staged and executed as UID 1000 in Linux QEMU.
- Next: Readline 8.3.6 and ncurses 6.6, then Binutils/GCC and glibc, ABI and physical activation gates. No change to installed ULTRA, no production signature/activation.
