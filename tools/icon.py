#!/usr/bin/env python3
"""icon.py FILE.bin CREATOR            puts MacBash's icon into a program (MacBinary), in place
icon.py --preview FOLDER            writes pictures of it: large.png, small.png, page.png and page-small.png, one pixel as 8

The icon is a compact Macintosh with the shell's prompt on its screen, and that of its text files a page with the prompt on it: 32 by 32 pixels for the Finder, and 16 by 16 for the
menu bar and lists, each in 256 colors, 16 colors and black and white. It is drawn here, by draw().
"""
import pathlib, struct, sys, zlib
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / 'target/sdk/tools/link'))

COLORS = {'line': 0x222222, 'body': 0xDDDDDD, 'light': 0xFFFFFF, 'shade': 0xAAAAAA, 'dark': 0x777777, 'black': 0x000000,
          'screen': 0x000033, 'glow': 0x003333, 'prompt': 0x66FF66, 'mark': 0x33CC33}
STEPS = (0xFF, 0xCC, 0x99, 0x66, 0x33, 0x00)
EIGHT = [r << 16 | g << 8 | b for r in STEPS for g in STEPS for b in STEPS][:215]       # the system's 256 colors
RAMP = (0xEE, 0xDD, 0xBB, 0xAA, 0x88, 0x77, 0x55, 0x44, 0x22, 0x11)
EIGHT += [v << 16 for v in RAMP] + [v << 8 for v in RAMP] + list(RAMP) + [v * 0x010101 for v in RAMP] + [0]
FOUR = [0xFFFFFF, 0xFCF305, 0xFF6402, 0xDD0806, 0xF20884, 0x4600A5, 0x0000D4, 0x02ABEA, 0x1FB714, 0x006411, 0x562C05, 0x90713A,
        0xC0C0C0, 0x808080, 0x404040, 0x000000]
DOLLAR = ('..#..', '.####', '#.#..', '.###.', '..#.#', '####.', '..#..')

def draw(size):
    """A list of rows with the names of the colors; None is where the desktop shows."""
    p = [[None] * size for _ in range(size)]
    def box(x0, y0, x1, y1, c):
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1): p[y][x] = c
    def text(x0, y0, rows, c):
        for y, row in enumerate(rows):
            for x, on in enumerate(row):
                if on == '#': p[y0 + y][x0 + x] = c
    def case(x0, y0, x1, y1):
        box(x0 + 1, y0, x1 - 1, y1, 'line'); box(x0, y0 + 1, x1, y1 - 1, 'line')
        box(x0 + 1, y0 + 1, x1 - 1, y1 - 1, 'body')
        box(x0 + 1, y0 + 1, x1 - 2, y0 + 1, 'light'); box(x0 + 1, y0 + 1, x0 + 1, y1 - 2, 'light')
        box(x1 - 1, y0 + 2, x1 - 1, y1 - 1, 'shade'); box(x0 + 2, y1 - 1, x1 - 1, y1 - 1, 'shade')
    if size == 32:
        box(6, 27, 25, 30, 'line'); box(7, 28, 24, 29, 'shade'); box(7, 28, 24, 28, 'dark')
        case(4, 1, 27, 27)
        box(7, 4, 24, 18, 'dark'); box(8, 5, 24, 18, 'light'); box(8, 5, 23, 17, 'line'); box(9, 6, 22, 16, 'screen')
        box(9, 6, 22, 6, 'glow'); box(9, 6, 9, 16, 'glow')
        text(11, 8, DOLLAR, 'prompt'); box(18, 8, 20, 14, 'prompt')
        box(16, 22, 24, 22, 'line'); box(16, 23, 24, 23, 'light'); box(19, 21, 21, 21, 'dark')
        box(7, 22, 9, 23, 'mark')
    else:
        box(3, 13, 12, 15, 'line'); box(4, 14, 11, 14, 'shade')
        case(1, 0, 14, 13)
        box(2, 2, 13, 10, 'line'); box(3, 3, 12, 9, 'screen')
        text(4, 3, DOLLAR, 'prompt'); box(10, 4, 11, 8, 'prompt')
        box(9, 12, 12, 12, 'line'); box(3, 12, 4, 12, 'mark')
    return p

def page(size):
    """As draw(), of a text file."""
    p = [[None] * size for _ in range(size)]
    x0, x1, y1, fold = (5, 26, 31, 7) if size == 32 else (2, 12, 15, 4)
    for y in range(y1 + 1):
        for x in range(x0, x1 + 1):
            cut = x - (x1 - fold) - y           # over 0: outside of the folded corner
            if cut > 0: continue
            edge = x in (x0, x1) or y in (0, y1) or cut == 0 or (y == fold and x >= x1 - fold) or (x == x1 - fold and y <= fold)
            p[y][x] = 'line' if edge else 'body' if y < fold and x > x1 - fold else 'light'
    if size == 32:
        for y, end in (22, 23), (25, 21), (28, 23):
            for x in range(8, end): p[y][x] = 'shade'
        for y in range(9, 20):
            for x in range(8, 24): p[y][x] = 'screen'
        for y, row in enumerate(DOLLAR):
            for x, on in enumerate(row):
                if on == '#': p[11 + y][10 + x] = 'prompt'
        for x in range(17, 21): p[17][x] = 'prompt'
    else:
        for y in range(6, 13):
            for x in range(4, 11): p[y][x] = 'screen'
        for x, y in (5, 7), (6, 8), (7, 9), (6, 10), (5, 11), (8, 11), (9, 11): p[y][x] = 'prompt'
    return p

def nearest(color, table):
    d = lambda c: sum(((c >> s & 255) - (color >> s & 255)) ** 2 for s in (16, 8, 0))
    return min(range(len(table)), key=lambda i: d(table[i]))

def bits(rows): return b''.join(int(''.join('1' if x else '0' for x in r), 2).to_bytes(len(r) // 8, 'big') for r in rows)

def resources(creator):
    out = []
    kinds = (32, b'ICN#', b'icl4', b'icl8'), (16, b'ics#', b'ics4', b'ics8')
    for number, picture, (size, one, four, eight) in [(n, f, k) for n, f in ((128, draw), (129, page)) for k in kinds]:
        p = picture(size)
        out.append((one, number, bits([[c in ('line', 'black', 'screen', 'glow', 'mark') for c in r] for r in p]) + bits([[c is not None for c in r] for r in p])))
        n4 = [[nearest(COLORS[c], FOUR) if c else 0 for c in r] for r in p]
        out.append((four, number, bytes(r[x] << 4 | r[x + 1] for r in n4 for x in range(0, size, 2))))
        out.append((eight, number, bytes(nearest(COLORS[c], EIGHT) if c else 0 for r in p for c in r)))
    both = struct.pack('>hhhhh', 1, 0, 128, 1, 129)     # the program, and its text files
    out.append((b'FREF', 128, struct.pack('>4shB', b'APPL', 0, 0)))
    out.append((b'FREF', 129, struct.pack('>4shB', b'TEXT', 1, 0)))
    out.append((b'BNDL', 128, struct.pack('>4shh', creator, 0, 1) + b'ICN#' + both + b'FREF' + both))
    out.append((creator, 0, b'\x07MacBash'))
    return out

def png(path, p, scale):
    n = len(p) * scale; raw = b''
    for r in p:
        line = b''.join((COLORS[c].to_bytes(3, 'big') + b'\xff' if c else b'\x63\x63\x9c\xff') * scale for c in r)
        raw += (b'\0' + line) * scale
    chunk = lambda t, b: struct.pack('>I', len(b)) + t + b + struct.pack('>I', zlib.crc32(t + b))
    path.write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', n, n, 8, 6, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b''))

if __name__ == '__main__':
    if len(sys.argv) != 3: sys.exit(__doc__)
    if sys.argv[1] == '--preview':
        folder = pathlib.Path(sys.argv[2])
        for name, p in ('large', draw(32)), ('small', draw(16)), ('page', page(32)), ('page-small', page(16)): png(folder / f'{name}.png', p, 8)
        sys.exit()
    import macres
    file = pathlib.Path(sys.argv[1]); creator = sys.argv[2].encode('mac_roman')
    name, kind, _, data, rsrc = macres.read_macbinary(file.read_bytes())
    new = resources(creator); taken = {(t, i) for t, i, _ in new}
    old = [x for x in macres.read_resource_fork(rsrc) if (x[0], x[1]) not in taken]
    b = bytearray(macres.macbinary(name, kind, creator, data, macres.resource_fork(old + new)))
    b[73] = 0x20            # the Finder flag "has a bundle", which is what makes it look for the icon
    struct.pack_into('>H', b, 124, macres.crc16_xmodem(b[:124]))
    file.write_bytes(b)
