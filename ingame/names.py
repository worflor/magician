"""One rule for each kind of name the scripts take from a scenario, a plan, a shot list, a pak or a command line:
a file written under an output folder, and a pak's slot in the game's addons folder."""
import os
import re

SLOT = re.compile(r"pak([0-9]{2})_dir\.vpk")


def slot_number(name):
    """NN of pakNN_dir.vpk, or None when `name` is no pak slot."""
    m = SLOT.fullmatch(name)
    return int(m[1]) if m else None


def installable(name):
    """A slot `magician install --as` takes: pak01_dir.vpk to pak99_dir.vpk, in lower case."""
    return bool(slot_number(name))


def outside(name):
    """What is wrong with `name` as a file under an output folder, or None. Subfolders are fine; a drive, a leading
    slash and `..` are not (Windows also reads `.. ` and `...` as more than a name)."""
    parts = re.split(r"[/\\]", name)
    if (name and parts[0] and ":" not in name and "\0" not in name
            and not any(p != "." and p and not p.rstrip(" .") for p in parts)):
        return None
    return f"{name!r} is not a name inside the output folder (no drive, leading slash or `..`)"


def inside(folder, name):
    """`name` under `folder`; ValueError when it would land anywhere else."""
    why = outside(name)
    if why:
        raise ValueError(why)
    return os.path.join(folder, name)
