# Dev server dashboard

A status page for a Linux machine that builds or tests something: CPU, GPU, memory and disk, and if you want it, the jobs and queues that run there. It is [tools/dev_dashboard/dev_dashboard.py](../tools/dev_dashboard/dev_dashboard.py) with one page beside it. It needs Python 3.8 or newer and nothing else, and it never changes anything on the machine.

It is not part of the game and knows nothing about DRIG. Everything special to a machine is in its settings file, which stays outside the repository.

## Start

Copy the folder `tools/dev_dashboard` to the server, then:

```sh
python3 dev_dashboard/dev_dashboard.py          # on the server
ssh -N -L 8765:127.0.0.1:8765 my-server         # on your PC, then open http://127.0.0.1:8765
```

The page listens on 127.0.0.1 only, so nobody reaches it without the ssh tunnel. `--port` changes the port, `--config` names another settings file, and `--once` prints the state as JSON and ends.

As a systemd service (`/etc/systemd/system/dev-dashboard.service`):

```ini
[Unit]
Description=Status page of this server on localhost
[Service]
User=me
ExecStart=/usr/bin/python3 /home/me/dev_dashboard/dev_dashboard.py
Restart=always
MemoryMax=400M
[Install]
WantedBy=multi-user.target
```

## What it reads

| Part | Source | State |
|---|---|---|
| CPU load | `/proc/stat`; two charts when the cores differ (Intel P and E cores, ARM big.LITTLE), otherwise one | Intel hybrid runs on a real server; the others are tested with made-up `/sys` files |
| CPU temperature | hwmon `coretemp` (Intel), `k10temp` and `zenpower` (AMD), then the thermal zones | as above |
| NVIDIA GPU | `nvidia-smi` | runs on a real server |
| AMD GPU | `amdgpu` files in `/sys/class/drm`: load, memory, power, temperature | tested with made-up files only |
| Intel GPU | idle time that `i915` and `xe` publish. The chart shows how long the GPU was **awake**, which is an upper bound of its load; there is no memory figure | tested with made-up files only |
| Memory, disk | `/proc/meminfo`, the root file system | runs on a real server |

Several cards of one maker are shown as one: mean load, summed power and memory, highest temperature. With cards of different makers, `"gpu"` picks one (`nvidia`, `amd`, `intel` or `none`). `auto` takes NVIDIA before AMD before Intel, so graphics inside the CPU do not hide a real card.

## History

A point is written every 10 seconds to `~/.local/share/dev-dashboard/history` and kept for four days. Ten-minute means go to `history-means` and are kept for ever (about 3 MB a year). The buttons 3h to 4d use the points, 8d, 16d and max the means. A time without data stays a gap.

## Settings

`~/.config/dev-dashboard.json`; every entry is optional, and an unknown name stops the start with a message. The defaults and a line about each are in `DEFAULTS` at the top of the program.

```json
{
  "title": "Build server",
  "cost": {"since": "2026-01-31 12:00", "per_hour": 0.5, "currency": "$"},
  "core_notes": {"efficiency": "long tests"},
  "background": {"cgroup": "/sys/fs/cgroup/idle.slice", "cores": "all"},
  "jobs_dir": "~/jobs",
  "locks_dir": "/var/lock/builds",
  "topics": [["web-", "Website"], ["api-", "API"]],
  "purposes": [["pytest|cargo test", "tests"], ["cargo build|make", "build"]],
  "results": {"0": ["ok", "ok"], "124": ["bad", "timed out"], "143": ["dim", "stopped"]}
}
```

- `background`: a cgroup whose CPU time is drawn in a lighter colour. `cores` is `all` or `performance`.
- `topics` name a job by the start of its ID, `purposes` by a pattern in its command. Your lists replace the defaults.
- `more_queues`: other queues on the same machine, listed below your own. Their jobs use the same files (`ID.pid`, `ID.rc`, `ID.log`), and the log says near its start for what a job waits and what it got. `waiting` and `running` are patterns for these lines with two groups, the slot's name and an ISO time; the later line counts:

  ```json
  "more_queues": [{"title": "Other project", "jobs_dir": "~/other/jobs", "topics": [["web-", "Website"]],
    "waiting": "^\\[queue\\] waiting for a (\\w+) slot since (\\S+)", "running": "^\\[queue\\] (\\w+) slot \\d+, started (\\S+)"}]
  ```
- `soak`: counts passed and failed lines of one log, for a test series that never ends.

### Jobs

Without `jobs_dir` and `locks_dir` the page shows the machine only. A job is a set of files in `jobs_dir`; whatever starts your jobs writes them:

| File | Content |
|---|---|
| `ID.sh` | the command; its time is the start of the job |
| `ID.pid` | process number |
| `ID.log` | output; the page shows its last line, and its end on a click |
| `ID.rc` | exit code, written at the end; its time is the end of the job |
| `ID.run` | optional: the wrapper script. `cd "folder"` and `timeout 45m` in it give the folder and the limit |

A queue slot in `locks_dir` is a file `NAME.by` (held) or `wait.ANYTHING` (waiting) with one line, `PID kind since HH:MM:SS limit 60m folder :: command`. Files of processes that no longer run are ignored. A job belongs to a slot when its ID is in the slot's command.

## Test

`python3 -I -m unittest discover -s tools/tests -p test_dev_dashboard.py` checks the history, the time windows, the job list and made-up machines with AMD, Intel and ARM parts. It runs on Windows too.
