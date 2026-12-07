"""Preserve coincident corners that can deform independently."""

import numpy as np


def weld(rest, object_ids, bindings, tolerance):
    position = np.round(rest / tolerance).astype(np.int64)
    key = np.column_stack((position, object_ids))
    _, first, inverse = np.unique(key, axis=0, return_index=True, return_inverse=True)
    bind_groups = inverse.reshape(-1)
    # A bind-position seam can be shared for topology and still have two independent skin bindings.
    # Only consult skin data on bind groups that actually have duplicate corners.
    counts = np.bincount(bind_groups)
    labels = bind_groups.copy()
    variants = {}
    next_id = len(first)
    for index in np.flatnonzero(counts[bind_groups] > 1):
        group = bind_groups[index]
        binding = bindings(index)
        alternatives = variants.setdefault(group, {})
        if binding not in alternatives:
            if alternatives:
                alternatives[binding] = next_id
                next_id += 1
            else:
                alternatives[binding] = group
        labels[index] = alternatives[binding]
    _, deformed_first, deformed_inverse = np.unique(labels, return_index=True, return_inverse=True)
    return first, bind_groups, deformed_first, deformed_inverse.reshape(-1)
