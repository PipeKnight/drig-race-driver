"""Keep a waiting Claude Code session's prompt cache warm: sleep under the 1-hour TTL, then exit.

Claude Code writes its prompt cache with a 1-hour TTL, the longest the API offers. A session
that waits longer than that for a build, gate or child rebuilds its whole context on wake-up,
at 2x the input price; one ordinary turn only reads the cache (about 1/40 of that) and resets
the timer (F1471). So a session that may wait longer than 55 minutes starts this script with
the shell tool's background option next to the job it waits for:

    py -I tools/cache_keepalive.py               # 55 minutes
    py -I tools/cache_keepalive.py --minutes 50

When its notice arrives and the job is still running, start it again in the same single call
and end the turn without other output. When the job finishes first, stop the keep-alive with
the task-stop tool. Python standard library only; prints one verdict line.
"""

import argparse
import sys
import time

TTL_MINUTES = 60
MARGIN_MINUTES = 3


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--minutes", type=float, default=55.0,
                        help="how long to sleep (default 55, at most 57)")
    args = parser.parse_args()
    if not 1 <= args.minutes <= TTL_MINUTES - MARGIN_MINUTES:
        print(f"cache-keepalive: FAIL --minutes must be 1..{TTL_MINUTES - MARGIN_MINUTES}")
        return 2
    time.sleep(args.minutes * 60)
    print(f"cache-keepalive: OK {args.minutes:g} min elapsed; if the job is still running, "
          "start this again and end the turn")
    return 0


if __name__ == "__main__":
    sys.exit(main())
