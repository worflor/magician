"""Output files that are whole or not there: written under another name beside their own, then moved into place."""
import contextlib
import os
import shutil


def partial_name(path):
    root, ext = os.path.splitext(path)
    return f"{root}.partial{ext}"   # the extension stays last: ffmpeg picks the container by it


def discard(path):
    with contextlib.suppress(FileNotFoundError):
        os.remove(path)


@contextlib.contextmanager
def written_whole(path):
    """A name to write to instead of `path`; it takes `path`'s place only when the block ends without an error."""
    partial = partial_name(path)
    try:
        yield partial
        os.replace(partial, path)
    finally:
        discard(partial)


def keep_copy(path, kept):
    """`kept` becomes the file at `path`, which stays where it is: a hard link where the drive has them, else a copy."""
    partial = partial_name(kept)
    discard(partial)
    try:
        os.link(path, partial)
    except OSError:
        shutil.copy2(path, partial)
    os.replace(partial, kept)
    discard(partial)   # replace does nothing when the two names are already one file
