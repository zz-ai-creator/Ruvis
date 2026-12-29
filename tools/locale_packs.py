"""Pack each <language[-Script][-REGION]>.json as an independent UTF-8 DataPack."""
import argparse
import json
from pathlib import Path
import re
import struct
import tempfile


TAG = re.compile(r"[a-z]{2,3}(?:-[A-Z][a-z]{3})?(?:-[A-Z]{2}|-[0-9]{3})?")
ENTRY = struct.Struct("<HI")


def _messages(pairs):
    # Validate before constructing a dict so repeated JSON keys cannot disappear.
    messages = {}
    for key, text in pairs:
        if not re.fullmatch(r"[1-9][0-9]{0,4}", key) or int(key) > 65535:
            raise ValueError(f"expected a resource ID from 1 to 65535, got {key!r}")
        resource = int(key)
        if resource in messages or not isinstance(text, str):
            raise ValueError(f"expected one string for resource {key}")
        messages[resource] = text.encode("utf-8")
    return messages


def _pack(path: Path) -> bytes:
    try:
        messages = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=_messages)
    except ValueError as error:
        raise ValueError(f"{path}: {error}") from error
    if not isinstance(messages, dict):
        raise ValueError(f"{path}: expected a JSON object")

    # Chromium DataPack v5, UTF-8, no aliases. The final ID 0 marks EOF.
    index = bytearray(struct.pack("<IB3xHH", 5, 1, len(messages), 0))
    start = len(index) + (len(messages) + 1) * ENTRY.size
    payload = bytearray()
    for resource, data in sorted(messages.items()):
        index.extend(ENTRY.pack(resource, start + len(payload)))
        if start + len(payload) + len(data) > 0xffff_ffff:
            raise ValueError(f"{path}: DataPack exceeds 32-bit offsets")
        payload.extend(data)
    index.extend(ENTRY.pack(0, start + len(payload)))
    return bytes(index + payload)


def stage_locales(source: Path, destination: Path, locales: list[str] | None = None) -> list[Path]:
    """Stage only the requested tags, or all JSON files in sorted order by default."""
    files = {p.name: p for p in source.iterdir() if p.name.lower().endswith(".json")}
    tags = sorted(name[:-5] for name in files) if locales is None else locales
    for tag in tags:
        if not isinstance(tag, str) or not TAG.fullmatch(tag) or tag in {"aux", "con", "nul", "prn"}:
            raise ValueError(f"invalid locale tag {tag!r}")
    if len(set(tags)) != len(tags):
        raise ValueError("duplicate locale selection")

    # Compare actual filenames even on case-insensitive filesystems.
    selected = {tag.lower(): tag for tag in tags}
    for name in files:
        tag = selected.get(name[:-5].lower())
        if tag and name != f"{tag}.json":
            raise ValueError(f"ambiguous locale filename {name!r}")
    packs = {}
    for tag in tags:
        path = files.get(f"{tag}.json")
        if not path or path.is_symlink() or not path.is_file():
            raise ValueError(f"expected a regular file at {source / (tag + '.json')}")
        packs[f"{tag}.pak"] = path

    if destination.resolve() != destination.parent.resolve() / destination.name:
        raise ValueError(f"refusing to stage into a linked directory {destination}")
    destination.mkdir(parents=True, exist_ok=True)
    for path in destination.iterdir():
        if path.suffix.lower() == ".pak" and path.stem.lower() in selected:
            if path.name not in packs or path.is_symlink() or not path.is_file():
                raise ValueError(f"unsafe or ambiguous locale output {path}")
    # Stage one language at a time and validate all inputs before updating any pack.
    # Replacement also protects unrelated hard links to an old pack.
    with tempfile.TemporaryDirectory(dir=destination) as temp:
        for name, path in packs.items():
            (Path(temp) / name).write_bytes(_pack(path))
        for name in packs:
            (Path(temp) / name).replace(destination / name)
    return [destination / name for name in packs]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--dest", type=Path, required=True, help="destination locales directory")
    parser.add_argument("--locales", help="exact tags separated by commas, e.g. zh-CN,zh-TW,en-US")
    args = parser.parse_args()
    tags = args.locales.split(",") if args.locales is not None else None
    try:
        for path in stage_locales(args.source, args.dest, tags):
            print(path)
    except (OSError, ValueError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
