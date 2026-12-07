"""Use each observation's own measurements when assessing motion."""

from math import dist

LIMITS = {
    "poke": ("depth_mm", "mm", 3, 20),
    "contact": ("length_cm", "cm", 2, 40),
    "float": ("gap_mm", "mm", 15, 20),
    "stretch": ("ratio", "x", 2, 150),
    "crush": ("ratio", "x", 0.35, 150),
    "spike": ("dev_cm", "cm", 0, 1),
}
SEVERITY = {"hidden": 0, "minor": 1, "review": 2, "defect": 3}


def metric(event):
    return LIMITS[event["kind"]][:2]


def grade(event):
    kind = event["kind"]
    field, _, size_limit, pixel_limit = LIMITS[kind]
    if event["vis_px"] <= 0:
        return "hidden"
    size = event.get(field)
    exceeds = size is not None and (size <= size_limit if kind == "crush" else size >= size_limit)
    if not exceeds or event["vis_px"] < pixel_limit:
        return "minor"
    return "review" if kind in ("crush", "stretch") else "defect"


def key(event):
    return tuple(event[field] for field in ("kind", "a", "b"))


def frame_key(event):
    return tuple(event[field] for field in ("kind", "clip", "frame", "region"))


def same_stock_site(event, stock):
    if SEVERITY[grade(stock)] < SEVERITY[grade(event)] or set((event["a_cls"], event["b_cls"])) != set((stock["a_cls"], stock["b_cls"])):
        return False
    if event.get("surface_materials") and stock.get("surface_materials"):
        if sorted(event["surface_materials"]) != sorted(stock["surface_materials"]):
            return False
    # Events use metres in the posed model's frame. A matching bone name alone can cover a whole limb.
    return bool(event.get("centroid") and stock.get("centroid") and dist(event["centroid"], stock["centroid"]) <= 0.02)


def witnesses(events):
    kind = events[0]["kind"]
    field, _ = metric(events[0])
    first = lambda e: (e["clip"], e["frame"], e.get("region", ""))
    peak = min(events, key=lambda e: ((1 if kind == "crush" else -1) * e.get(field, 0), first(e)))
    visible = min(events, key=lambda e: (-e["vis_px"], first(e)))
    failing = min((e for e in events if grade(e) == "defect"), key=first, default=None)
    return {"largest": peak, "most_visible": visible, "first_failing": failing}
