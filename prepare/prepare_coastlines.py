"""Create a JSON file ready for plotting with Plotly.

Use cartopy to access Natural Earth's coastline data. Write a JSON
file that can be use as track in the Plotly JavaScript library.

Dependencies:
- cartopy
- shapely
"""

import json

import cartopy
import numpy as np
import shapely


def default(array):
    """Convert numpy array to list of rounded floats for JSON serialization."""
    if isinstance(array, np.ndarray):
        array = list(array.round(3))
        for i, r in enumerate(array):
            if np.isnan(r):
                array[i] = None
    return array


def coastlines_to_coords(feature="coastline", resolution="50m", bbox=(-20, 50, 30, 70)):
    """Get lon, lat coordinate lists representing coastlines."""
    f = cartopy.feature.NaturalEarthFeature("physical", feature, resolution)
    xx = []
    yy = []
    for geom in f.intersecting_geometries(bbox):
        for g in getattr(geom, "geoms", [geom]):
            if len(xx) > 0:
                xx.append([np.nan])
                yy.append([np.nan])
            x, y = shapely.get_coordinates(g).T
            xx.append(x)
            yy.append(y)
    xx = np.concatenate(xx)
    yy = np.concatenate(yy)
    return xx, yy


def export_coastlines(target, **kwargs):
    """Export coastline data to JSON such that it can be used with Plotly."""
    xx, yy = coastlines_to_coords(**kwargs)
    obj = {
        "type": "scatter",
        "mode": "lines",
        "showlegend": False,
        "zorder": 2,
        "opacity": 0.5,
        "hoverinfo": "skip",
        "line": {"color": "#ddd", "width": 1},
        "x": xx,
        "y": yy,
    }
    with open(target, "w") as file:
        json.dump(obj, file, default=default)


if __name__ == "__main__":
    from sys import argv

    export_coastlines(argv[1] if len(argv) == 2 else "coastlines.json")
