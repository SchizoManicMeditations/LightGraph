"""Reading and writing .amxd containers.

Layout (all chunk sizes little-endian uint32):

    "ampf" <4>  device type, see DEVICE_TYPES
    "meta" <4>  4 zero bytes
    "ptch" <n>  the patcher, one of:
                  - plain:  UTF-8 JSON followed by b"\n\x00"
                  - frozen: b"mx@c" container (big-endian header) holding the JSON plus
                            any frozen dependencies, indexed by a trailing "dlst" directory

Encrypted devices (Ableton's built-ins) add a "ciph" chunk and cannot be read.
"""

import json
import struct
from pathlib import Path

DEVICE_TYPES = {
    b"aaaa": "audio",
    b"mmmm": "midi",
    b"iiii": "instrument",
    b"nagg": "midi_generator",       # Live 12 MIDI Tool
    b"natt": "midi_transformation",  # Live 12 MIDI Tool
}
TYPE_CODES = {v: k for k, v in DEVICE_TYPES.items()}


class AmxdError(Exception):
    pass


def _chunks(data):
    i = 0
    while i + 8 <= len(data):
        tag = data[i:i + 4]
        size = struct.unpack("<I", data[i + 4:i + 8])[0]
        if i + 8 + size > len(data):
            raise AmxdError(f"chunk {tag!r} at {i} claims {size} bytes, only {len(data) - i - 8} remain")
        yield tag, data[i + 8:i + 8 + size]
        i += 8 + size
    if i != len(data):
        raise AmxdError(f"{len(data) - i} trailing bytes after last chunk")


def _frozen_files(blob):
    """Split an mx@c container into {filename: bytes}; the device patcher is the first entry."""
    header_size, _, dir_offset = struct.unpack(">III", blob[4:16])
    dlst = blob[dir_offset:]
    if dlst[:4] != b"dlst":
        raise AmxdError("frozen device has no dlst directory")
    files = {}
    i = 8
    while i + 8 <= len(dlst):
        tag, size = dlst[i:i + 4], struct.unpack(">I", dlst[i + 4:i + 8])[0]
        if tag != b"dire":
            break
        entry, j = {}, i + 8
        while j < i + size:
            ftag, fsize = dlst[j:j + 4], struct.unpack(">I", dlst[j + 4:j + 8])[0]
            entry[ftag] = dlst[j + 8:j + fsize]
            j += fsize
        name = entry[b"fnam"].rstrip(b"\x00").decode("utf-8", "replace")
        off = struct.unpack(">I", entry[b"of32"][:4])[0]
        sz = struct.unpack(">I", entry[b"sz32"][:4])[0]
        files[name] = blob[off:off + sz]
        i += size
    return files


def read(path):
    """Return (device_type, patcher_json, frozen_files). device_type is 'audio' | 'midi' | 'instrument'."""
    data = Path(path).read_bytes()
    chunks = dict(_chunks(data))
    if b"ampf" not in chunks:
        raise AmxdError("missing ampf chunk")
    devtype = DEVICE_TYPES.get(chunks[b"ampf"])
    if devtype is None:
        raise AmxdError(f"unknown device type {chunks[b'ampf']!r}")
    if b"ciph" in chunks:
        raise AmxdError("encrypted device")
    blob = chunks.get(b"ptch")
    if blob is None:
        raise AmxdError("missing ptch chunk")

    frozen = {}
    if blob[:4] == b"mx@c":
        frozen = _frozen_files(blob)
        if not frozen:
            raise AmxdError("frozen device has an empty directory")
        text = next(iter(frozen.values()))
        frozen = dict(list(frozen.items())[1:])
    else:
        if not blob.endswith(b"\n\x00"):
            raise AmxdError("plain ptch chunk must end with newline + NUL")
        text = blob
    try:
        patcher = json.loads(text.rstrip(b"\x00\n").decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as e:
        raise AmxdError(f"patcher JSON does not parse: {e}") from e
    return devtype, patcher, frozen


def write(path, patcher, devtype, frozen=None):
    """Write a device. devtype: 'audio' | 'midi' | 'instrument'.

    frozen: {filename: patcher_json} of dependencies (pfft~ / poly~ patchers...) to freeze into
    the device. Without it the device is written plain; with it, as an mx@c container.
    """
    if frozen:
        body = _freeze(Path(path).name, patcher, frozen)
    else:
        body = json.dumps(patcher, indent=1).encode("utf-8") + b"\n\x00"
    data = (b"ampf" + struct.pack("<I", 4) + TYPE_CODES[devtype]
            + b"meta" + struct.pack("<I", 4) + b"\x00\x00\x00\x00"
            + b"ptch" + struct.pack("<I", len(body)) + body)
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    Path(path).write_bytes(data)


def _field(tag, value):
    return tag + struct.pack(">I", 8 + len(value)) + value


def _freeze(device_name, patcher, frozen):
    """An mx@c container: header, the device JSON, each dependency, then the dlst directory
    (the layout Max writes when it freezes a device; see _frozen_files for the reader)."""
    import time
    files = [(device_name, json.dumps(patcher, indent=1).encode("utf-8") + b"\n", 0x11)]
    files += [(name, json.dumps(dep, indent=1).encode("utf-8") + b"\n", 0)
              for name, dep in frozen.items()]
    mdat = struct.pack(">I", (int(time.time()) + 2082844800) & 0xFFFFFFFF)  # seconds since 1904
    blob, entries, offset = b"", b"", 16
    for name, content, flag in files:
        fnam = name.encode("utf-8")
        fnam += b"\x00" * (4 - len(fnam) % 4)  # NUL-terminated, padded to 4 bytes
        entry = (_field(b"type", b"JSON") + _field(b"fnam", fnam)
                 + _field(b"sz32", struct.pack(">I", len(content)))
                 + _field(b"of32", struct.pack(">I", offset))
                 + _field(b"vers", b"\x00" * 4) + _field(b"flag", struct.pack(">I", flag))
                 + _field(b"mdat", mdat))
        entries += _field(b"dire", entry)
        blob += content
        offset += len(content)
    dlst = _field(b"dlst", entries)
    return b"mx@c" + struct.pack(">III", 16, 0, offset) + blob + dlst
