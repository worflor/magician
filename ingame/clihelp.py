"""`--help` anywhere on a command line asks for help: one answer for every Python tool behind `magician`."""


def asked(args):
    """Whether these arguments ask for help. What follows a `--` is someone else's command line."""
    args = list(args)
    if "--" in args:
        args = args[:args.index("--")]
    return "--help" in args or "-h" in args
