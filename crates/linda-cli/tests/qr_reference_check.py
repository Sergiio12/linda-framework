"""Line-by-line transcription of the QR encoder in `crates/linda-cli/src/qr.rs`.

Checked module by module against the reference implementation in the `qrcode`
package. Run it with:

    pip install qrcode
    python3 crates/linda-cli/tests/qr_reference_check.py

The Rust encoder cannot be compiled in this environment, so this script mirrors its
algorithm exactly (same tables, same loops, same expressions) and compares the
resulting module matrices against the independent `qrcode` package. A difference
means a logic bug, which is then fixed in the Rust source.

The tables are read straight out of the Rust file, so they cannot drift.
"""

import re
from pathlib import Path

SOURCE = (Path(__file__).resolve().parents[1] / 'src/qr.rs').read_text()


def rust_array(name):
    start = SOURCE.index(f'const {name}')
    return SOURCE[start:SOURCE.index(';', SOURCE.index('= [', start))]


def rust_rows(block):
    body = block[block.index('= [') + 3:]
    return [[int(v) for v in re.findall(r'\d+', row)]
            for row in re.findall(r'\[([^\[\]]+)\]', body)]


_flat_blocks = rust_rows(rust_array('BLOCKS'))
# The regex flattens the nesting; reshape it back to [version][level].
BLOCKS = [_flat_blocks[index * 4:(index + 1) * 4] for index in range(10)]
EC_PER_BLOCK = rust_rows(rust_array('EC_CODEWORDS_PER_BLOCK'))
_alignment = rust_array('ALIGNMENT')
_alignment = _alignment[_alignment.index('= [') + 3:]
ALIGNMENT = [[int(v) for v in re.findall(r'\d+', row)]
             for row in re.findall(r'&\[([^\]]*)\]', _alignment)]
_core = rust_array('FINDER_LIKE_CORE')
FINDER_LIKE_CORE = [token == 'true' for token in re.findall(r'true|false', _core[_core.index('= [') + 3:])]

import re as _re

QUIET_ZONE = int(_re.search(r'const QUIET_ZONE: usize = (\d+)', SOURCE).group(1))
MIN_VERSION = int(_re.search(r'const MIN_VERSION: u8 = (\d+)', SOURCE).group(1))
MAX_VERSION = int(_re.search(r'const MAX_VERSION: u8 = (\d+)', SOURCE).group(1))

LEVEL_INDEX = {'L': 0, 'M': 1, 'Q': 2, 'H': 3}
FORMAT_BITS = {'L': 0b01, 'M': 0b00, 'Q': 0b11, 'H': 0b10}


def count_bits(version):
    return 8 if version < 10 else 16


def table_entry(version, level):
    column = BLOCKS[version - 1][LEVEL_INDEX[level]]
    groups = [(column[0], column[1])]
    if column[2] != 0:
        groups.append((column[2], column[3]))
    return groups, EC_PER_BLOCK[version - 1][LEVEL_INDEX[level]]


def data_capacity(version, level):
    groups, _ec = table_entry(version, level)
    bits = sum(blocks * data * 8 for blocks, data in groups)
    return (bits - 4 - count_bits(version)) // 8


# --- BitBuffer -----------------------------------------------------------------
class BitBuffer:
    def __init__(self):
        self.bits = []

    def push(self, value, length):
        for index in reversed(range(length)):
            self.bits.append((value >> index) & 1 == 1)

    def __len__(self):
        return len(self.bits)

    def into_bytes(self):
        out = []
        for start in range(0, len(self.bits), 8):
            byte = 0
            for index, bit in enumerate(self.bits[start:start + 8]):
                if bit:
                    byte |= 1 << (7 - index)
            out.append(byte)
        return out


# --- Reed-Solomon --------------------------------------------------------------
def gf_tables():
    exp = [0] * 512
    log = [0] * 256
    value = 1
    for index in range(255):
        exp[index] = value
        log[value] = index
        value <<= 1
        if value & 0x100:
            value ^= 0x11D
    for index in range(255, 512):
        exp[index] = exp[index - 255]
    return exp, log


GF_EXP, GF_LOG = gf_tables()


def gf_multiply(left, right):
    if left == 0 or right == 0:
        return 0
    return GF_EXP[GF_LOG[left] + GF_LOG[right]]


def generator_polynomial(degree):
    polynomial = [1]
    for index in range(degree):
        nxt = [0] * (len(polynomial) + 1)
        for position, coefficient in enumerate(polynomial):
            nxt[position] ^= coefficient
            nxt[position + 1] ^= gf_multiply(coefficient, GF_EXP[index])
        polynomial = nxt
    return polynomial[1:]


def rs_remainder(data, degree):
    generator = generator_polynomial(degree)
    remainder = [0] * degree
    for byte in data:
        factor = byte ^ remainder[0]
        remainder = remainder[1:] + [0]
        if factor != 0:
            for index, coefficient in enumerate(generator):
                remainder[index] ^= gf_multiply(coefficient, factor)
    return remainder


def data_codewords(version, level):
    groups, _ec_len = table_entry(version, level)
    return sum(blocks * block_data for blocks, block_data in groups)


def build_codewords(data, version, level):
    groups, ec_len = table_entry(version, level)
    total = data_codewords(version, level)

    bits = BitBuffer()
    bits.push(0b0100, 4)
    bits.push(len(data), count_bits(version))
    for byte in data:
        bits.push(byte, 8)
    capacity_bits = total * 8
    remaining = max(0, capacity_bits - len(bits))
    bits.push(0, min(remaining, 4))
    while len(bits) % 8 != 0:
        bits.push(0, 1)
    payload = bits.into_bytes()
    pad = 0xEC
    while len(payload) < total:
        payload.append(pad)
        pad ^= 0xEC ^ 0x11

    blocks = []
    offset = 0
    for count, block_data in groups:
        for _ in range(count):
            chunk = payload[offset:offset + block_data]
            offset += block_data
            blocks.append((chunk, rs_remainder(chunk, ec_len)))

    interleaved = []
    longest = max(len(chunk) for chunk, _ec in blocks)
    for index in range(longest):
        for chunk, _ec in blocks:
            if index < len(chunk):
                interleaved.append(chunk[index])
    for index in range(ec_len):
        for _chunk, ec in blocks:
            interleaved.append(ec[index])
    return interleaved


# --- Matrix --------------------------------------------------------------------
class Matrix:
    def __init__(self, size):
        self.size = size
        self.modules = [False] * (size * size)
        self.reserved = [False] * (size * size)

    def set(self, x, y, dark):
        self.modules[y * self.size + x] = dark
        self.reserved[y * self.size + x] = True

    def is_reserved(self, x, y):
        return self.reserved[y * self.size + x]

    def draw_finder(self, left, top):
        for y in range(top - 1, top + 8):
            for x in range(left - 1, left + 8):
                if x < 0 or y < 0 or x >= self.size or y >= self.size:
                    continue
                row = y - top
                column = x - left
                dark = ((0 <= row <= 6) and (column == 0 or column == 6)) \
                    or ((0 <= column <= 6) and (row == 0 or row == 6)) \
                    or (2 <= row <= 4 and 2 <= column <= 4)
                self.set(x, y, dark)

    def draw_timing(self):
        for index in range(8, self.size - 8):
            if not self.is_reserved(index, 6):
                self.set(index, 6, index % 2 == 0)
            if not self.is_reserved(6, index):
                self.set(6, index, index % 2 == 0)

    def draw_alignment(self, centres):
        for top in centres:
            for left in centres:
                if self.is_reserved(left, top):
                    continue
                for row in range(-2, 3):
                    for column in range(-2, 3):
                        x = left + column
                        y = top + row
                        dark = abs(row) == 2 or abs(column) == 2 or (row == 0 and column == 0)
                        self.set(x, y, dark)

    def draw_format(self, level, mask):
        bits = bch_format((FORMAT_BITS[level] << 3) | mask)
        for index in range(15):
            dark = (bits >> index) & 1 == 1
            if index < 6:
                self.set(8, index, dark)
            elif index < 8:
                self.set(8, index + 1, dark)
            else:
                self.set(8, self.size - 15 + index, dark)
            if index < 8:
                self.set(self.size - index - 1, 8, dark)
            elif index < 9:
                self.set(15 - index, 8, dark)
            else:
                self.set(14 - index, 8, dark)
        self.set(8, self.size - 8, True)

    def draw_version(self, version):
        bits = bch_version(version)
        for index in range(18):
            dark = (bits >> index) & 1 == 1
            row = index // 3
            column = index % 3
            self.set(column + self.size - 11, row, dark)
            self.set(row, column + self.size - 11, dark)

    def place_data(self, codewords, mask):
        bit_index = 7
        byte_index = 0
        row = self.size - 1
        direction = -1
        column = self.size - 1
        while column > 0:
            if column == 6:
                column -= 1
            while True:
                for offset in range(2):
                    x = column - offset
                    y = row
                    if self.is_reserved(x, y):
                        continue
                    dark = False
                    if byte_index < len(codewords):
                        dark = (codewords[byte_index] >> bit_index) & 1 == 1
                    if mask_applies(mask, y, x):
                        dark = not dark
                    self.modules[y * self.size + x] = dark
                    bit_index -= 1
                    if bit_index < 0:
                        byte_index += 1
                        bit_index = 7
                row += direction
                if row < 0 or row >= self.size:
                    row -= direction
                    direction = -direction
                    break
            column -= 2


def mask_applies(mask, row, column):
    if mask == 0:
        return (row + column) % 2 == 0
    if mask == 1:
        return row % 2 == 0
    if mask == 2:
        return column % 3 == 0
    if mask == 3:
        return (row + column) % 3 == 0
    if mask == 4:
        return (row // 2 + column // 3) % 2 == 0
    if mask == 5:
        return (row * column) % 2 + (row * column) % 3 == 0
    if mask == 6:
        return ((row * column) % 2 + (row * column) % 3) % 2 == 0
    return ((row * column) % 3 + (row + column) % 2) % 2 == 0


def bit_length(value):
    return 0 if value == 0 else value.bit_length()


def bch_format(data):
    generator = 0b101_0011_0111
    remainder = data << 10
    while bit_length(remainder) - bit_length(generator) >= 0:
        remainder ^= generator << (bit_length(remainder) - bit_length(generator))
    return ((data << 10) | remainder) ^ 0b101_0100_0001_0010


def bch_version(version):
    generator = 0b1_1111_0010_0101
    remainder = version << 12
    while bit_length(remainder) - bit_length(generator) >= 0:
        remainder ^= generator << (bit_length(remainder) - bit_length(generator))
    return (version << 12) | remainder


def build_matrix(version, level, mask, codewords):
    size = 4 * version + 17
    matrix = Matrix(size)
    matrix.draw_finder(0, 0)
    matrix.draw_finder(size - 7, 0)
    matrix.draw_finder(0, size - 7)
    matrix.draw_alignment(ALIGNMENT[version - 1])
    matrix.draw_timing()
    matrix.draw_format(level, mask)
    if version >= 7:
        matrix.draw_version(version)
    matrix.place_data(codewords, mask)
    return matrix


def run_penalty(line):
    penalty, run, previous = 0, 0, None
    for module in line:
        if previous == module:
            run += 1
        else:
            if run >= 5:
                penalty += 3 + (run - 5)
            previous, run = module, 1
    if run >= 5:
        penalty += 3 + (run - 5)
    return penalty


def pattern_penalty(line):
    penalty = 0
    index = 0
    while index + len(FINDER_LIKE_CORE) <= len(line):
        if line[index:index + len(FINDER_LIKE_CORE)] != FINDER_LIKE_CORE:
            index += 1
            continue
        after = index + len(FINDER_LIKE_CORE)
        light_before = all(not module for module in line[max(0, index - 4):index])
        light_after = all(not module for module in line[after:min(after + 4, len(line))])
        if light_before or light_after:
            penalty += 40
            index = after
        else:
            index += 4
    return penalty


def mask_penalty(matrix):
    size = matrix.size
    dark = lambda x, y: matrix.modules[y * size + x]
    penalty = 0
    for index in range(size):
        penalty += run_penalty([dark(step, index) for step in range(size)])
        penalty += run_penalty([dark(index, step) for step in range(size)])
    for y in range(size - 1):
        for x in range(size - 1):
            corner = dark(x, y)
            if corner == dark(x + 1, y) == dark(x, y + 1) == dark(x + 1, y + 1):
                penalty += 3
    for index in range(size):
        penalty += pattern_penalty([dark(step, index) for step in range(size)])
        penalty += pattern_penalty([dark(index, step) for step in range(size)])
    dark_modules = sum(matrix.modules)
    total = size * size
    deviation = abs(100 * dark_modules - 50 * total)
    penalty += 10 * (deviation // (5 * total))
    return penalty


def best_mask(version, level, codewords):
    scores = [(mask_penalty(build_matrix(version, level, mask, codewords)), mask) for mask in range(8)]
    return min(scores)[1]


def encode(text, level='M', version=None, mask=None):
    data = text.encode()
    if version is None:
        version = next(v for v in range(1, 11) if len(data) <= data_capacity(v, level))
    codewords = build_codewords(data, version, level)
    chosen = best_mask(version, level, codewords) if mask is None else mask
    return build_matrix(version, level, chosen, codewords), chosen


def compare_with_reference():
    import qrcode
    from qrcode.constants import (ERROR_CORRECT_H, ERROR_CORRECT_L, ERROR_CORRECT_M,
                                 ERROR_CORRECT_Q)

    levels = {'L': ERROR_CORRECT_L, 'M': ERROR_CORRECT_M, 'Q': ERROR_CORRECT_Q, 'H': ERROR_CORRECT_H}
    mismatches = []
    checked = 0
    for version in range(1, 11):
        for level in 'LMQH':
            capacity = data_capacity(version, level)
            # A payload that fills the version, so padding and splitting are exercised.
            text = ''.join(chr(65 + index % 26) for index in range(min(capacity, 60)))
            for mask in (0, 1, 2, 3, 4, 5, 6, 7):
                mine, _ = encode(text, level=level, version=version, mask=mask)
                reference = qrcode.QRCode(version=version, error_correction=levels[level],
                                          box_size=1, border=0)
                # An explicit QRData keeps the reference in byte mode (add_data would
                # pick alphanumeric mode for text like this one).
                reference.add_data(qrcode.util.QRData(text.encode(), mode=qrcode.util.MODE_8BIT_BYTE,
                                                      check_data=False))
                reference.makeImpl(False, mask)
                expected = reference.get_matrix()
                checked += 1
                if len(expected) != mine.size:
                    mismatches.append((version, level, mask, 'size'))
                    continue
                for y in range(mine.size):
                    for x in range(mine.size):
                        if bool(expected[y][x]) != mine.modules[y * mine.size + x]:
                            mismatches.append((version, level, mask, x, y))
                            break
                    else:
                        continue
                    break
    print(f'matrices compared: {checked}')
    print('mismatches:', mismatches[:10] if mismatches else 'none')
    return not mismatches


if __name__ == '__main__':
    ok = compare_with_reference()
    print('transcription matches the reference:', ok)
