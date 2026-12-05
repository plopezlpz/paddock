"""Opt-in cold/warm check: python3 tests/rex-directory.py HOST.
Uses a disposable local session and cache; no input or edits on HOST. Measures
from starting a local picker to observing @HOST on its Sessions screen. Output
contains only timings, not session names or terminal captures.
"""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def rex(*args):
    return subprocess.check_output(['rex', '--autostart=false', *args], text=True, timeout=15)


def measure(host, session, root):
    binary = os.environ.get('PADDOCK_TEST_BIN', str(Path(__file__).resolve().parents[1] / 'target/release/paddock'))
    start = time.monotonic()
    block = json.loads(rex('run', '-s', session, '--focus=false', '--shell=none', '--json', '--',
                           'env', '-u', 'TMUX', 'XDG_CACHE_HOME=' + root, 'XDG_STATE_HOME=' + root,
                           binary, '--tab', 'sessions'))['block_ids'][0]
    try:
        cached = first = None
        filtered = False
        while time.monotonic() - start < 90:
            screen = rex('capture', '-s', session, '-b', block, '--trim')
            if not filtered and '› filter' in screen:
                rex('send', '-s', session, '-b', block, host)
                filtered = True
            rows = [line for line in screen.splitlines() if '@' + host in line]
            if filtered and rows:
                now = round(1000 * (time.monotonic() - start))
                if first is None:
                    first = now
                if any('· cached' in r for r in rows):
                    if cached is None:
                        cached = now
                elif not any('· away' in r for r in rows):
                    return f'first={first} ms cached={cached} live={now} ms'
            time.sleep(.015)
        raise RuntimeError('No live session row: host must be configured, reachable and have at least one session')
    finally:
        rex('block', 'close', '-s', session, block)


if __name__ == '__main__':
    if len(sys.argv) != 2:
        sys.exit('usage: python3 tests/rex-directory.py HOST')
    with tempfile.TemporaryDirectory() as root:
        session = json.loads(rex('new', f'paddock-directory-test-{os.getpid()}', '--json'))['session_id']
        try:
            for run in ('cold', 'warm', 'warm'):
                print(run, measure(sys.argv[1], session, root), flush=True)
        finally:
            rex('kill', session)
