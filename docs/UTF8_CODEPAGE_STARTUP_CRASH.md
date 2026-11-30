# UTF-8 code page startup crash: root cause

Recorded: 30 November 2026. On a PC where Windows uses UTF-8 as the system code page (ACP 65001), the original grid.exe quits during start-up and then crashes with `0xc0000005` at RVA `0x801796`. Earlier experiments ([COMPATIBILITY_MEMORY_PATCHES.md](COMPATIBILITY_MEMORY_PATCHES.md), hypothesis H003) showed that the process code page decides the outcome. This doc names the API and the code path. Log entry: F1021.

## Summary

GRID runs a background check that compares every top-level window's class and title, and every process's module name, against an encrypted list of tool names. The match uses `StrStrIA` from shlwapi. One entry of the list decrypts to an empty string.

- `StrStrIA(text, "")` returns NULL under code pages 1252 and 932. A standalone test program (private, `local/sortmodes/strtest/`) shows this.
- Under code page 65001, the same call returns a match for any text that contains a non-ASCII byte. On this PC the first such text was the window title `Intel® Graphics Software`.
- The check then sets its flag. The update task reads the flag and posts the application exit message, so the game shuts down normally from its main loop.
- The shutdown path then faults: the update-task shutdown reaches the broadcaster teardown while the sound output was never created. That is the `0x801796` access violation.

So the crash is a side effect of an orderly exit that the code page triggered. Mode lists, memory pools and file paths are not involved (the F1018 proxy A/B also ruled out the mode list).

## Code path

Addresses are virtual addresses in the unpacked executable (image base 0x400000). Names are working names.

| Address | Name | Role |
|---|---|---|
| 0x0080D600 | `cheat_check_owner_ctor` | Constructs the check owner (vtable 0xCFF8A0), stored at update task +0x2414; flag at owner +0x84. |
| 0x0080D670 | `cheat_check_owner_dtor` | Destroys it. |
| 0x007F94F0 | `cheat_check_worker_ctor` | Creates the worker object (vtable 0xCFF06C) with a pointer to the flag. |
| 0x007F9550 | `cheat_check_worker_init` | Loads user32 and psapi and resolves EnumWindows, GetWindowTextA, GetClassNameA, EnumProcesses, EnumProcessModules, GetModuleBaseNameA through obfuscated names. |
| 0x007EDFC0 | `obfuscated_load_library` | LoadLibrary of a name stored with every character shifted by one. |
| 0x007EE000 | `obfuscated_get_proc_address` | GetProcAddress with the same encoding. |
| 0x0080D6D0 | `cheat_check_worker_tick` | Enumerates windows and processes, ORs each match into the flag, then waits 10 s. |
| 0x007F95E0 | `cheat_check_enum_windows_callback` | Reads class and title (0x80 bytes each) and calls the matcher. |
| 0x007F9690 | `cheat_check_process_scan` | OpenProcess(0x410) and GetModuleBaseNameA for up to 0x400 processes, then the matcher. |
| 0x007EE050 | `cheat_check_match_name` | Decrypts the 47 list entries and returns true when `StrStrIA(class, entry)` or `StrStrIA(title, entry)` is non-NULL. |
| 0x00CFC368 | `cheat_check_name_list` | The encrypted list (0x20 dwords per entry, rolling XOR key). |
| 0x007EDFA0 | `cheat_check_worker_shutdown` | Stops the worker. |
| 0x00644C60 | `update_task_work` | Reads the flag at 0x644D12 and posts the exit message (class 0xCD83D4, restart 0) at 0x644D23/0x644D48. |
| 0x005ACF10 | `post_message` | Posts a message to the application. |
| 0x005E4DD0 | `bind_message` | Binds a message class to a handler. |
| 0x005D8290 | `app_init_bind_messages` | Application initialisation; binds the exit message. |
| 0x005D1A60 | `app_exit_message_handler` | Handles the exit message and ends the main loop. |
| 0x005DA7C0 | `win_main` | WinMain. |
| 0x005CC2B0 | `app_main_loop` | Main loop. |
| 0x00A6A8F0 | `message_pump` | Windows message pump. |
| 0x005D7050 | `app_shutdown` | Application shutdown; signals the task quit event. |
| 0x008684C0 | `signal_task_quit` | Signals a task's quit event. |
| 0x00A6FD50 | `set_event_wrapper` | SetEvent wrapper. |
| 0x00A7D530 | `wait_for_multiple_wrapper` | WaitForMultipleObjects wrapper used by the task loop. |
| 0x00A6FEB0 | `task_run_loop` | Task thread loop. |
| 0x00A6FF20 | `task_stop` | Stops a task. |
| 0x00654190 | `update_task_shutdown` | Update-task shutdown; calls the broadcaster teardown. |
| 0x0049FC60 | `broadcaster_teardown` | Teardown that meets the missing sound output and faults (RVA 0x801796). |
| 0x00872580 | `update_task_tick` | Update-task tick (vtable 0xCE96B0). |
| 0x006791F0 | `update_task_init` | Update-task init (vtable 0xCE96B0). |

The decrypted list and the decompiled functions stay private under `local/re-cache/` and `local/sortmodes/`.

## Fixes

- **Per-process code page** (earlier workaround): an `activeCodePage` manifest in a private executable copy (`en-US`, or the owner's locale) avoids the match.
- **Proxy DLL** (this work): the [dirt-d3d9-sortmodes](https://github.com/vladimir-djokic/dirt-d3d9-sortmodes) proxy, patched locally to wrap the exe's `StrStrIA` import. An empty needle returns NULL, and every other call goes to the real function. It is general: no exe addresses, on by default, `[compat] empty_search_fix=0` turns it off. With the owner's approval it was sent upstream on 30 November 2026 as [vladimir-djokic/dirt-d3d9-sortmodes#1](https://github.com/vladimir-djokic/dirt-d3d9-sortmodes/pull/1) (fork PipeKnight/dirt-d3d9-sortmodes, branch `fix-utf8-codepage`).
- **DRIG** does not run this check and is not affected.

## Verification (30 November 2026, MSVC x86 build of the patched proxy)

Runs of 45 s each in the research copy, with the proxy installed and `log=1`. The runs used private unpacked executables with an application manifest for the code page; the original Steam exe could not be started outside Steam, and the owner's Steam launch options point at the research copy.

| Exe (process code page) | `empty_search_fix` | Result |
|---|---|---|
| UTF-8 manifest (65001) | 1 | Alive at 45 s, window `GRID`, no fault |
| UTF-8 manifest (65001) | 0 | `0xc0000005` at `0x00801796` |
| Legacy manifest (1252) | 1 | Alive, no fault |
| Research copy (1251) | 1 | Alive, no fault |

In every run the proxy log reported `wrapped 1 StrStrIA import(s)`. Not verified: a race, and the original protected Steam exe started directly with the proxy. The MinGW build was not tried locally; the upstream CI builds pull requests with MinGW.
