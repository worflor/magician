"""The command line, read one way by every Python tool behind `magician`: `--help` anywhere asks for help, an option's
word is read by `value` and a number by `number`, which say what is wrong instead of failing further on."""
import math
import sys


def asked(args):
    """Whether these arguments ask for help. What follows a `--` is someone else's command line."""
    args = list(args)
    if "--" in args:
        args = args[:args.index("--")]
    return "--help" in args or "-h" in args


def value(args, name, default=None):
    """The word after `name`, else `default`. An option with nothing after it is an error, not the next option."""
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
    if not math.isfinite(n):
        sys.exit(f"{name} wants {kind}, got {word!r}")
    if lowest is not None and n < lowest:
        sys.exit(f"{name} is at least {lowest}, got {word}")
    if above is not None and n <= above:
        sys.exit(f"{name} is more than {above}, got {word}")
    return n
