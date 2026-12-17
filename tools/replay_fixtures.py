#!/usr/bin/env python3
"""Replays the sample logs (data/fixtures) into a folder as if EVE were writing them now.

Usage: python tools/replay_fixtures.py <empty folder> [--pace SECONDS]

Writes Gamelogs/ and Chatlogs/ under the folder with today's date in the file names, the
headers first, then one log line every --pace seconds (default 1.5) with the current EVE time
(UTC) in place of the original time. Encodings and CRLF line ends are kept (game logs UTF-8,
chat logs UTF-16 with a byte order mark).

Point Vigil at the folder to watch the tiles react without EVE running (PowerShell):
    $env:VIGIL_LOGS_DIR = "C:\\temp\\vigil-demo"; npm run tauri dev

The fixture files themselves are only read, never changed. Refuses to write into a real
EVE logs folder.
"""
import argparse, datetime, os, re, sys, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FIXTURES = os.path.join(ROOT, 'data', 'fixtures')
STAMP = re.compile(r'\[ \d{4}\.\d\d\.\d\d \d\d:\d\d:\d\d \]')
NAME_TIME = re.compile(r'\d{8}_\d{6}')
STARTED = re.compile(r'(Session [Ss]tarted:\s*)(.+?)(\s*)$')


def now_utc():
    return datetime.datetime.now(datetime.timezone.utc)


def read(path):
    raw = open(path, 'rb').read()
    if raw[:2] == b'\xff\xfe':
        return raw[2:].decode('utf-16-le'), 'utf-16-le', b'\xff\xfe'
    return raw.decode('utf-8'), 'utf-8', b''


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('out', help='folder to write into (made if missing)')
    ap.add_argument('--pace', type=float, default=1.5, help='seconds between lines')
    args = ap.parse_args()

    out = os.path.abspath(args.out)
    if re.search(r'[\\/]EVE[\\/]logs[\\/]?$', out, re.I):
        sys.exit('Refusing to write into a real EVE logs folder: pick an empty demo folder.')

    start = now_utc()
    files, lines = [], []
    for sub in ('Gamelogs', 'Chatlogs'):
        os.makedirs(os.path.join(out, sub), exist_ok=True)
        for name in sorted(os.listdir(os.path.join(FIXTURES, sub))):
            text, enc, bom = read(os.path.join(FIXTURES, sub, name))
            dest = os.path.join(out, sub, NAME_TIME.sub(start.strftime('%Y%m%d_%H%M%S'), name, count=1))
            header = []
            for row in text.split('\r\n'):
                if STAMP.search(row):
                    lines.append((STAMP.search(row).group(0), len(files), row))
                elif not lines or lines[-1][1] != len(files):
                    header.append(STARTED.sub(lambda m: m[1] + start.strftime('%Y.%m.%d %H:%M:%S') + m[3], row))
            with open(dest, 'wb') as f:
                f.write(bom + ''.join(r + '\r\n' for r in header).encode(enc))
            files.append((dest, enc))
            print('writing', os.path.relpath(dest, out))

    # Original order by time (the stamps sort as text), then file order.
    lines.sort(key=lambda x: (x[0], x[1]))
    print(f'{len(lines)} lines, one every {args.pace} s. Ctrl+C to stop.')
    for _, i, row in lines:
        time.sleep(args.pace)
        dest, enc = files[i]
        row = STAMP.sub(now_utc().strftime('[ %Y.%m.%d %H:%M:%S ]'), row, count=1)
        with open(dest, 'ab') as f:
            f.write((row + '\r\n').encode(enc))
        print(os.path.basename(dest)[:24].ljust(24), row.lstrip('\ufeff')[:110])
    print('done')


if __name__ == '__main__':
    main()
