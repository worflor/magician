"""The command line, read one way by every Python tool behind `magician`: `--help` anywhere asks for help, an option's
word is read by `value` and a number by `number`, which say what is wrong instead of failing further on."""
import math
import sys


def ours(args):
    """The arguments that are this tool's: what follows a `--` is someone else's command line."""
    args = list(args)
    return args[:args.index("--")] if "--" in args else args


def finite(n):
    """Whether `n` is a number to count with. A whole number too long to be a float is none."""
    try:
        return math.isfinite(n)
    except OverflowError:
        return False


def asked(args):
    """Whether these arguments ask for help."""
    args = ours(args)
    return "--help" in args or "-h" in args


def value(args, name, default=None):
    """The word after `name`, else `default`. An option with nothing after it is an error, not the next option."""
    args = ours(args)
    if name not in args:
        return default
    i = args.index(name)
    if i + 1 >= len(args) or args[i + 1].startswith("--"):
        sys.exit(f"{name} needs a value")
    return args[i + 1]


def number(args, name, default, cast=float, lowest=None, above=None):
    """`value` as a number (`cast` int for a whole one), at least `lowest` or more than `above` when those are given."""
    word = value(args, name)
    if word is None:
        return default
    kind = "a whole number" if cast is int else "a number"
    try:
        n = cast(word)
    except ValueError:
        sys.exit(f"{name} wants {kind}, got {word!r}")
    if not finite(n):
        sys.exit(f"{name} wants {kind}, got {word!r}")
    if lowest is not None and n < lowest:
        sys.exit(f"{name} is at least {lowest}, got {word}")
    if above is not None and n <= above:
        sys.exit(f"{name} is more than {above}, got {word}")
    return n
