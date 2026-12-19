"""Create zarr dataset from fluxie data.

Dependencies:
- fluxie
- xarray
- yaml
- zarr
"""

import logging
from pathlib import Path

import numpy as np
import xarray as xr
import yaml
import zarr
from fluxie.operators.convert import scale_variables
from fluxie.operators.flux_timeseries_resample import resample_flux

logging.basicConfig(
    format="%(asctime)s %(levelname)s:%(message)s",
    level=logging.INFO,
    datefmt="%I:%M:%S",
)
logger = logging.getLogger("prepdata")


def resample_yearly(ds: xr.Dataset) -> xr.Dataset:
    (ds,) = resample_flux({"": ds}, ["year"], True).values()
    return ds


def rename_attrs(attrs: dict) -> None:
    """Unify attribute names, fix typos."""
    rename = {"refernce": "references", "reference": "references"}
    for old, new in rename.items():
        if old in attrs and new not in attrs:
            attrs[new] = attrs.pop(old)


def get_flux_path(directory: Path, model_species, freq):
    fname = directory / f"{model_species}_{freq}.nc"
    if fname.exists():
        return fname, None
    fname = directory / f"{model_species}_{freq}_flux.nc"
    if fname.exists():
        return fname, None
    fname = directory / f"{model_species}_monthly.nc"
    if fname.exists():
        return fname, freq
    fname = directory / f"{model_species}_monthly_flux.nc"
    if fname.exists():
        return fname, freq
    return None, None


def sel_partial(ds, sel):
    sel = {k: v for k, v in sel.items() if k in ds}
    try:
        return ds.sel(sel)
    except KeyError:
        sel2 = {}
        for key, vals in sel.items():
            if isinstance(vals, slice):
                sel2[key] = vals
            else:
                sel2[key] = [v for v in vals if v in ds[key]]
        return ds.sel(sel2)


def fluxie_to_zarr(
    source: Path,
    target: Path,
    config: dict | Path | str,
    models: list[str] | None = None,
    species: list[str] | None = None,
    frequencies: list[str] | None = None,
) -> None:
    if not source.exists():
        raise FileNotFoundError(f"Source directory not found: {source}")
    # Part 1: Parse arguments.
    if not isinstance(config, dict):
        with open(config) as file:
            config = yaml.load(file, yaml.Loader)
    species_info = config["species_info"]
    model_info = config["model_info"]
    selection = config.get("selection")
    if selection:
        for key, val in selection.items():
            if isinstance(val, dict):
                assert set(val) == {"min", "max"}
                if key == "time":
                    val = {k: np.datetime64(v) for k, v in val.items()}
                selection[key] = slice(val["min"], val["max"])
    if models is None:
        models = list(model_info)
    if species is None:
        species = list(species_info)
    if frequencies is None:
        frequencies = ["yearly", "monthly"]

    # Part 2: Process data.
    root = zarr.group(target, overwrite=True)
    attrs = {
        "models": models,
        "model_names": [m.replace("_", " ") for m in models],
        "species": species,
        "species_names": [species_info[s].get("name", s) for s in species],
        "frequencies": frequencies,
    }
    unit_keys = ("flux_unit", "country_flux_unit")
    countries = []
    country_names = {}
    time_start = np.datetime64("3000-01-01")
    time_end = np.datetime64("1000-01-01")
    logger.info(f"Processing {models}, {species}, {frequencies}")
    for i, model in enumerate(models):
        model_dir = source / model.split("_")[0]
        if not model_dir.exists():
            continue
        model_group = root.create_group(model, overwrite=True)
        model_attrs = {}
        for spec in species:
            if not (model_dir / spec).exists():
                continue
            spec_info = species_info[spec]
            units = {k: spec_info[k] for k in unit_keys}
            species_group = model_group.create_group(spec, overwrite=True)
            for freq in frequencies:
                fname, resample = get_flux_path(
                    model_dir / spec, f"{model}_{spec}", freq
                )
                if fname is None:
                    logger.warning(f"Missing data for {model} {spec} {freq}")
                    continue
                logger.info(f"Start processing {model} {spec} {freq}")
                freq_group = species_group.create_group(freq, overwrite=True)
                with xr.open_dataset(fname) as ds:
                    if selection:
                        ds = sel_partial(ds, selection)
                    if resample == "yearly":
                        ds = resample_yearly(ds)
                    elif resample != None:
                        logger.warning(f"Resampling to {resample} is not implemented")
                        continue
                    ds = scale_variables(
                        model.split("_")[0],
                        ds,
                        **units,
                        species_info=spec_info,
                    )
                    country_name = ds.get("country_name", ds.country).values
                    for c, cn in zip(ds.country.values, country_name):
                        if c not in country_names:
                            countries.append(c)
                            country_names[c] = cn
                    time_start = min(time_start, ds.time.values[0].astype("M8[D]"))
                    time_end = max(time_end, ds.time.values[-1].astype("M8[D]"))
                    save_single_model(freq_group, ds, freq)
                    rename_attrs(ds.attrs)
                    for key, val in ds.attrs.items():
                        if model_attrs.setdefault(key, val) != val:
                            model_attrs[key] = None
        minfo = model_info.get(model, {})
        model_attrs.setdefault("name", minfo.get("name", model.replace("_", " ")))
        model_attrs.setdefault("color", minfo.get("color", "#404040"))
        model_attrs.setdefault("citation", minfo.get("citation", ""))
        model_group.update_attributes(
            {k: v for k, v in model_attrs.items() if v is not None}
        )
    attrs.update(
        countries=countries,
        country_names=[country_names.get(c, c) for c in countries],
        year_start=int(str(time_start.astype("M8[Y]"))),
        year_end=int(str(time_end.astype("M8[Y]"))),
    )
    attrs.update(config.get("global_attributes", {}))
    root.update_attributes(attrs)


def format_times(time, frequency):
    unit = frequency[0].upper()
    return time.astype(f"M8[{unit}]").astype(str)


def save_single_model(root: zarr.group, ds_in: xr.Dataset, frequency: str) -> None:
    grp_country = root.create_group("country")
    upper_bound = ds_in.flux_total_prior.quantile(0.995).item()
    grp_grid = root.create_group("grid", attributes={"upper_bound": upper_bound})
    nc = ds_in.sizes["country"]
    nt = ds_in.sizes["time"]
    nlon = ds_in.sizes["longitude"]
    nlat = ds_in.sizes["latitude"]
    country = grp_country.create_array(
        "country", shape=(nc,), dtype=str, dimension_names=("country",)
    )
    country[:] = ds_in.country.values
    lat = grp_grid.create_array(
        "latitude", shape=(nlat,), dtype="f8", dimension_names=("latitude",)
    )
    lat[:] = ds_in.latitude.values
    lon = grp_grid.create_array(
        "longitude", shape=(nlon,), dtype="f8", dimension_names=("longitude",)
    )
    lon[:] = ds_in.longitude.values
    if "country_name" in ds_in:
        country_name = grp_country.create_array(
            "country_name", shape=(nc,), dtype=str, dimension_names=("country",)
        )
        country_name[:] = ds_in.country_name.values
    for group in (grp_country, grp_grid):
        time = group.create_array(
            "time", shape=(nt,), dtype=str, dimension_names=("time",)
        )
        time[:] = format_times(ds_in.time.values, frequency)
    add_data(
        ds_in,
        grp_country,
        ("time", "country"),
        (nt, nc),
        suffix="_country",
    )
    add_data(
        ds_in,
        grp_grid,
        ("time", "latitude", "longitude"),
        (nt, nlat, nlon),
        dtype="f4",
    )


def add_data(ds, group, dims, shape, suffix="", dtype="f8"):
    for pr in ("prior", "posterior"):
        da = ds[f"flux_total_{pr}{suffix}"].transpose(*dims)
        attrs = {"units": da.units}
        arr = group.create_array(
            pr,
            shape=shape,
            dtype=dtype,
            dimension_names=dims,
            attributes=attrs,
        )
        arr[:] = da
        attrs["percentiles"] = list(ds.percentile.values)
        arr = group.create_array(
            f"percentile_{pr}",
            shape=(2, *shape),
            dtype=dtype,
            dimension_names=("percentile", *dims),
            attributes=attrs,
        )
        da = ds[f"percentile_flux_total_{pr}{suffix}"].transpose("percentile", *dims)
        arr[:] = da


if __name__ == "__main__":
    basedir = Path(__file__).absolute().parent
    fluxie_to_zarr(
        source=basedir.parent / "data" / "fluxie_data",
        target=basedir.parent / "data" / "fluxes.zarr",
        config=basedir / "config.yml",
    )
