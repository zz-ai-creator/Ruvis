"""Stage Windows Skia data for tools that relocate executables."""
import hashlib
import shutil
from pathlib import Path


def copy_icu(source: Path, destination: Path):
    """Older builds embed their data. A shared directory must use one data file."""
    data = source / "icudtl.dat"
    target = destination / data.name
    try:
        stream = data.open("rb")
    except FileNotFoundError:
        return
    with stream:
        try:
            output = target.open("xb")
        except FileExistsError:
            with target.open("rb") as existing:
                digest = hashlib.file_digest(existing, "sha256").digest()
                if digest != hashlib.file_digest(stream, "sha256").digest():
                    raise ValueError(f"Conflicting ICU data: {data} and {target}") from None
            return
        try:
            with output:
                shutil.copyfileobj(stream, output)
        except OSError:
            target.unlink(missing_ok=True)
            raise
