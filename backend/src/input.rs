use std::error::Error;

use ndarray::{Array2, Array3, Array4, Axis, Order, s};
use serde_json::{Value, from_value};
use zarrs::array::{Array, ArraySubset};
use zarrs::filesystem::FilesystemStore;
use zarrs::group::Group;
use zarrs::storage::ReadableStorage;

use crate::types::{
    Citation, CommonMetadata, GridData, LatLonBounds, Metadata, TimeSeriesData, UserError,
};

macro_rules! get_attr {
    ($object:ident, $key:literal) => {
        if let Some(var) = $object.attributes().get($key) {
            if let Value::String(s) = var {
                Some(s.to_string())
            } else {
                None
            }
        } else {
            None
        }
    };
}

fn get_species_name(
    attrs: &serde_json::map::Map<String, Value>,
    species: &String,
) -> Option<String> {
    let species_vec: Vec<String> = from_value(attrs.get("species")?.clone()).ok()?;
    let name_vec: Vec<String> = from_value(attrs.get("species_names")?.clone()).ok()?;
    let idx = species_vec.iter().position(|s| s == species)?;
    Some(name_vec.get(idx)?.to_string())
}

fn get_start_end_idcs(v: &Vec<f64>, start: &f64, end: &f64) -> (usize, usize) {
    let start_idx;
    let end_idx;
    if v.is_sorted() {
        if start <= v.first().unwrap_or(&1e6) {
            start_idx = 0;
        } else {
            match v.binary_search_by(|x| x.total_cmp(start)) {
                Ok(x) => start_idx = x,
                Err(x) => start_idx = std::cmp::min(x, v.len() - 1),
            }
        }
        if end <= start {
            end_idx = start_idx + 1;
        } else if end >= v.last().unwrap_or(&-1e6) {
            end_idx = v.len();
        } else {
            match v.binary_search_by(|x| x.total_cmp(end)) {
                Ok(x) => end_idx = std::cmp::max(x, start_idx + 1),
                Err(x) => end_idx = std::cmp::max(x, start_idx + 1),
            }
        }
    } else {
        eprintln!("Warning: vector is not sorted!");
        start_idx = 0;
        end_idx = v.len();
    }
    (start_idx, end_idx)
}

fn get_common_metadata(
    base_path: &String,
    model: &String,
    species: &String,
) -> Result<CommonMetadata, Box<dyn Error>> {
    let store: ReadableStorage = std::sync::Arc::new(FilesystemStore::new(base_path)?);
    let group = Group::open(store.clone(), "/")?;
    let species_name = get_species_name(group.attributes(), species).unwrap_or(species.to_string());
    let group = Group::open(store, &format!("/{model}"))?;
    let model_name = get_attr!(group, "model_name").unwrap_or(model.replace("_", " "));
    let copyright = get_attr!(group, "copyright").unwrap_or("".to_string());
    let citation = get_attr!(group, "citation").unwrap_or("".to_string());
    let license = get_attr!(group, "license").unwrap_or("".to_string());
    let color = get_attr!(group, "color").unwrap_or("#404040".to_string());
    Ok(CommonMetadata {
        model: model.to_string(),
        model_name,
        copyright,
        citation: Citation(citation),
        license,
        color,
        species: species.to_string(),
        species_name: species_name,
    })
}

pub fn get_all_common_metadata(
    base_path: &String,
    species: &String,
) -> Result<Vec<CommonMetadata>, Box<dyn Error>> {
    let store: ReadableStorage = std::sync::Arc::new(FilesystemStore::new(base_path)?);
    let group = Group::open(store, "/")?;
    let Some(value) = group.attributes().get("models") else {
        eprintln!("Missing models attribute in root");
        return Result::Err(Box::new(UserError));
    };
    let models: Vec<String> = from_value(value.clone())?;
    let mut results = Vec::<CommonMetadata>::with_capacity(models.len());
    for model in models {
        if let Ok(data) = get_common_metadata(base_path, &model, species) {
            results.push(data);
        }
    }
    Ok(results)
}

fn get_global_bounds_grid(base_path: &String, species: &String) -> Result<f64, Box<dyn Error>> {
    let store: ReadableStorage = std::sync::Arc::new(FilesystemStore::new(base_path)?);
    let group = Group::open(store, "/")?;
    let Some(dict) = group.attributes().get("bounds_grid") else {
        eprintln!("Missing global bounds_grid attribute");
        return Result::Err(Box::new(UserError));
    };
    let Some(val) = dict.get(species) else {
        eprintln!("Missing {species} in global bounds_grid attribute");
        return Result::Err(Box::new(UserError));
    };
    let Some(num) = val.as_number() else {
        eprintln!("Invalid global bounds_grid attribute");
        return Result::Err(Box::new(UserError));
    };
    Ok(num.as_f64().unwrap_or(0.0))
}

fn get_bounds_grid(store: &ReadableStorage) -> f64 {
    if let Ok(group) = Group::open(store.clone(), "/") {
        if let Some(val) = group.attributes().get("upper_bound") {
            if let Some(bnd) = val.as_number() {
                return bnd.as_f64().unwrap_or(0.0);
            }
        }
    }
    0.0
}

pub fn get_grid_data(
    base_path: &String,
    model: &String,
    species: &String,
    frequency: &String,
    variable: &String,
    time: &String,
    bounds: &LatLonBounds,
) -> Result<GridData, Box<dyn Error>> {
    let common = get_common_metadata(base_path, model, species)?;
    let path = format!("{base_path}/{model}/{species}/{frequency}/grid");
    let store: ReadableStorage = std::sync::Arc::new(FilesystemStore::new(path)?);
    let upper_bound = if let Ok(val) = get_global_bounds_grid(base_path, species) {
        val
    } else {
        get_bounds_grid(&store)
    };

    // Read coordinates
    let time_arr = Array::open(store.clone(), "/time")?;
    let time_arr: Vec<String> = time_arr.retrieve_array_subset(&time_arr.subset_all())?;
    let idx;
    let actual_time;
    if let Some(i) = time_arr.iter().position(|t| t == time) {
        idx = i;
        actual_time = time.to_string();
    } else {
        eprintln!("Time not found: {time}");
        if time_arr.len() < 1 {
            return Result::Err(Box::new(UserError));
        }
        let first = time_arr.first().unwrap();
        if time < first {
            actual_time = first.to_string();
            idx = 0;
        } else {
            idx = time_arr.len() - 1;
            actual_time = time_arr[idx].to_string();
        }
    };
    let lon_arr = Array::open(store.clone(), "/longitude")?;
    let lon: Vec<f64> = lon_arr.retrieve_array_subset(&lon_arr.subset_all())?;
    let lat_arr = Array::open(store.clone(), "/latitude")?;
    let lat: Vec<f64> = lat_arr.retrieve_array_subset(&lat_arr.subset_all())?;
    let (lon_start_idx, lon_end_idx) = get_start_end_idcs(&lon, &bounds.lon_min, &bounds.lon_max);
    let (lat_start_idx, lat_end_idx) = get_start_end_idcs(&lat, &bounds.lat_min, &bounds.lat_max);
    let idx = idx.try_into().unwrap();

    // Read data
    let expected_shape: [u64; 3] = [
        time_arr.len().try_into().unwrap(),
        lat.len().try_into().unwrap(),
        lon.len().try_into().unwrap(),
    ];
    let expected_dims = Some(vec![
        Some(String::from("time")),
        Some(String::from("latitude")),
        Some(String::from("longitude")),
    ]);
    let subset = ArraySubset::new_with_start_shape(
        vec![
            idx,
            lat_start_idx.try_into().unwrap(),
            lon_start_idx.try_into().unwrap(),
        ],
        vec![
            1,
            (lat_end_idx - lat_start_idx).try_into().unwrap(),
            (lon_end_idx - lon_start_idx).try_into().unwrap(),
        ],
    )?;
    let units: Option<String>;
    let var3: Array3<f32> = if variable == "increment" {
        let post_arr = Array::open(store.clone(), "/posterior")?;
        if (post_arr.shape() != expected_shape) || (*post_arr.dimension_names() != expected_dims) {
            eprintln!("Unexpected shape or dimensions of posterior");
            return Result::Err(Box::new(UserError));
        };
        units = get_attr!(post_arr, "units");
        let prior_arr = Array::open(store.clone(), "/prior")?;
        if (prior_arr.shape() != expected_shape) || (*prior_arr.dimension_names() != expected_dims)
        {
            eprintln!("Unexpected shape or dimensions of prior");
            return Result::Err(Box::new(UserError));
        };
        if get_attr!(post_arr, "units") != units {
            eprintln!("Mismatch in units between prior and posterior");
            return Result::Err(Box::new(UserError));
        }
        let post: Array3<f32> = post_arr.retrieve_array_subset(&subset)?;
        let prior: Array3<f32> = prior_arr.retrieve_array_subset(&subset)?;
        post - prior
    } else {
        let var_arr = Array::open(store.clone(), &format!("/{variable}"))?;
        if (var_arr.shape() != expected_shape) || (*var_arr.dimension_names() != expected_dims) {
            eprintln!("Unexpected shape or dimensions of variable");
            return Result::Err(Box::new(UserError));
        };
        units = get_attr!(var_arr, "units");
        var_arr.retrieve_array_subset(&subset)?
    };
    let values = var3.index_axis(Axis(0), 0).to_shared();
    Ok(GridData {
        common,
        time: actual_time,
        variable: variable.to_string(),
        units: units.unwrap_or("unknown".to_string()),
        upper_bound,
        latitude: lat[lat_start_idx..lat_end_idx].to_vec(),
        longitude: lon[lon_start_idx..lon_end_idx].to_vec(),
        values,
    })
}

pub fn get_all_meteogram_data(
    base_path: &String,
    species: &String,
    frequency: &String,
    bounds: &LatLonBounds,
) -> Result<Vec<TimeSeriesData<f32>>, Box<dyn Error>> {
    let store: ReadableStorage = std::sync::Arc::new(FilesystemStore::new(base_path)?);
    let group = Group::open(store, "/")?;
    let Some(value) = group.attributes().get("models") else {
        eprintln!("Missing models attribute in root");
        return Result::Err(Box::new(UserError));
    };
    let models: Vec<String> = from_value(value.clone())?;
    let mut results = Vec::<TimeSeriesData<f32>>::with_capacity(models.len());
    for model in models {
        if let Ok(data) = get_meteogram_data(base_path, &model, species, frequency, bounds) {
            results.push(data);
        }
    }
    Ok(results)
}

fn get_meteogram_bounds(
    lat: &Vec<f64>,
    lon: &Vec<f64>,
    lat_start: &usize,
    lat_end: &usize,
    lon_start: &usize,
    lon_end: &usize,
) -> LatLonBounds {
    let lat0 = lat[*lat_start];
    let lat1 = lat[*lat_end - 1];
    let lon0 = lon[*lon_start];
    let lon1 = lon[*lon_end - 1];
    let dlat = (lat1 - lat0) / ((lat_end - lat_start) as f64);
    let dlon = (lon1 - lon0) / ((lon_end - lon_start) as f64);
    LatLonBounds {
        lat_min: lat0 - dlat,
        lat_max: lat1 + dlat,
        lon_min: lon0 - dlon,
        lon_max: lon1 + dlon,
    }
}

fn get_meteogram_label(bounds: &LatLonBounds) -> String {
    let part1 = if bounds.lat_max <= 0.0 {
        format!("{0:.1}–{1:.1} °S", -bounds.lat_max, -bounds.lat_min)
    } else {
        format!("{0:.1}–{1:.1} °N", bounds.lat_min, bounds.lat_max)
    };
    let part2 = if bounds.lon_max <= 0.0 {
        format!("{0:.1}–{1:.1} °W", -bounds.lon_max, -bounds.lon_min)
    } else {
        format!("{0:.1}–{1:.1} °E", bounds.lon_min, bounds.lon_max)
    };
    part1 + ", " + &part2
}

pub fn get_meteogram_data(
    base_path: &String,
    model: &String,
    species: &String,
    frequency: &String,
    bounds: &LatLonBounds,
) -> Result<TimeSeriesData<f32>, Box<dyn Error>> {
    // Read metadata
    let common = get_common_metadata(base_path, model, species)?;
    let path = format!("{base_path}/{model}/{species}/{frequency}/grid");
    let store: ReadableStorage = std::sync::Arc::new(FilesystemStore::new(path)?);

    // Read coordinates
    let time_arr = Array::open(store.clone(), "/time")?;
    let time: Vec<String> = time_arr.retrieve_array_subset(&time_arr.subset_all())?;
    let lon_arr = Array::open(store.clone(), "/longitude")?;
    let lon: Vec<f64> = lon_arr.retrieve_array_subset(&lon_arr.subset_all())?;
    let lat_arr = Array::open(store.clone(), "/latitude")?;
    let lat: Vec<f64> = lat_arr.retrieve_array_subset(&lat_arr.subset_all())?;
    let (lon_start_idx, lon_end_idx) = get_start_end_idcs(&lon, &bounds.lon_min, &bounds.lon_max);
    let (lat_start_idx, lat_end_idx) = get_start_end_idcs(&lat, &bounds.lat_min, &bounds.lat_max);
    let bounds = get_meteogram_bounds(
        &lat,
        &lon,
        &lat_start_idx,
        &lat_end_idx,
        &lon_start_idx,
        &lon_end_idx,
    );
    let label = get_meteogram_label(&bounds);

    // Read data
    let expected_shape: [u64; 3] = [
        time.len().try_into().unwrap(),
        lat.len().try_into().unwrap(),
        lon.len().try_into().unwrap(),
    ];
    let expected_dims = Some(vec![
        Some("time".to_string()),
        Some("latitude".to_string()),
        Some("longitude".to_string()),
    ]);
    let subset = ArraySubset::new_with_start_shape(
        vec![
            0,
            lat_start_idx.try_into().unwrap(),
            lon_start_idx.try_into().unwrap(),
        ],
        vec![
            time.len().try_into().unwrap(),
            (lat_end_idx - lat_start_idx).try_into().unwrap(),
            (lon_end_idx - lon_start_idx).try_into().unwrap(),
        ],
    )?;
    let nt = time.len().try_into().unwrap();
    let nlatlon = ((lat_end_idx - lat_start_idx) * (lon_end_idx - lon_start_idx))
        .try_into()
        .unwrap();
    let prior_arr = Array::open(store.clone(), "/prior")?;
    if (prior_arr.shape() != expected_shape) || (*prior_arr.dimension_names() != expected_dims) {
        eprintln!("Unexpected shape or dimensions of prior");
        return Result::Err(Box::new(UserError));
    };
    let units = get_attr!(prior_arr, "units");
    let prior_arr: Array3<f32> = prior_arr.retrieve_array_subset(&subset)?;
    let prior = prior_arr
        .to_shape(((nt, nlatlon), Order::RowMajor))
        .unwrap()
        .mean_axis(Axis(1))
        .unwrap()
        .to_vec();

    let post_arr = Array::open(store.clone(), "/posterior")?;
    if get_attr!(post_arr, "units") != units {
        eprintln!("Mismatch in units for prior and posterior");
        return Result::Err(Box::new(UserError));
    };
    if (post_arr.shape() != expected_shape) || (*post_arr.dimension_names() != expected_dims) {
        eprintln!("Unexpected shape or dimensions of posterior");
        return Result::Err(Box::new(UserError));
    };
    let post_arr: Array3<f32> = post_arr.retrieve_array_subset(&subset)?;
    let posterior = post_arr
        .to_shape(((nt, nlatlon), Order::RowMajor))
        .unwrap()
        .mean_axis(Axis(1))
        .unwrap()
        .to_vec();

    let expected_shape: [u64; 4] = [
        2,
        time.len().try_into().unwrap(),
        lat.len().try_into().unwrap(),
        lon.len().try_into().unwrap(),
    ];
    let subset = ArraySubset::new_with_start_shape(
        vec![
            0,
            0,
            lat_start_idx.try_into().unwrap(),
            lon_start_idx.try_into().unwrap(),
        ],
        vec![
            2,
            time.len().try_into().unwrap(),
            (lat_end_idx - lat_start_idx).try_into().unwrap(),
            (lon_end_idx - lon_start_idx).try_into().unwrap(),
        ],
    )?;
    let expected_dims = Some(vec![
        Some("percentile".to_string()),
        Some("time".to_string()),
        Some("latitude".to_string()),
        Some("longitude".to_string()),
    ]);
    let pct_arr = Array::open(store.clone(), "/percentile_posterior")?;
    if get_attr!(pct_arr, "units") != units {
        eprintln!("Mismatch in units for percentile_posterior and prior/posterior");
        return Result::Err(Box::new(UserError));
    };
    if (pct_arr.shape() != expected_shape) || (*pct_arr.dimension_names() != expected_dims) {
        eprintln!("Unexpected shape or dimensions of percentile_posterior");
        return Result::Err(Box::new(UserError));
    };
    let pct_arr: Array4<f32> = pct_arr.retrieve_array_subset(&subset)?;
    let pct = pct_arr
        .to_shape(((2, nt, nlatlon), Order::RowMajor))
        .unwrap()
        .mean_axis(Axis(2))
        .unwrap();
    let posterior_lower: Vec<f32> = pct.slice(s![0, ..]).to_vec();
    let posterior_upper: Vec<f32> = pct.slice(s![1, ..]).to_vec();

    Ok(TimeSeriesData {
        common,
        label,
        units: units.unwrap_or("unknown".to_string()),
        bounds: Some(bounds),
        time: time,
        prior,
        posterior,
        posterior_lower,
        posterior_upper,
    })
}

pub fn get_all_country_data(
    base_path: &String,
    species: &String,
    frequency: &String,
    country: &String,
) -> Result<Vec<TimeSeriesData<f64>>, Box<dyn Error>> {
    let store: ReadableStorage = std::sync::Arc::new(FilesystemStore::new(base_path)?);
    let group = Group::open(store, "/")?;
    let Some(value) = group.attributes().get("models") else {
        eprintln!("Missing models attribute in root");
        return Result::Err(Box::new(UserError));
    };
    let models: Vec<String> = from_value(value.clone())?;
    let mut results = Vec::<TimeSeriesData<f64>>::with_capacity(models.len());
    for model in models {
        if let Ok(data) = get_country_data(&base_path, &model, species, frequency, country) {
            results.push(data);
        }
    }
    Ok(results)
}

pub fn get_country_data(
    base_path: &String,
    model: &String,
    species: &String,
    frequency: &String,
    country: &String,
) -> Result<TimeSeriesData<f64>, Box<dyn Error>> {
    // Read metadata for model
    let common = get_common_metadata(base_path, model, species)?;
    let path = format!("{base_path}/{model}/{species}/{frequency}/country");

    // Read coordiantes
    let store: ReadableStorage = std::sync::Arc::new(FilesystemStore::new(path)?);
    let time_arr = Array::open(store.clone(), "/time")?;
    let time: Vec<String> = time_arr.retrieve_array_subset(&time_arr.subset_all())?;
    let country_arr = Array::open(store.clone(), "/country")?;
    let country_arr: Vec<String> = country_arr.retrieve_array_subset(&country_arr.subset_all())?;
    let Some(idx) = country_arr.iter().position(|c| c == country) else {
        eprintln!("Country not found: {country}");
        return Result::Err(Box::new(UserError));
    };
    let idx = idx.try_into().unwrap();
    let nc = country_arr.len().try_into().unwrap();
    let nt = time.len().try_into().unwrap();
    let subset = ArraySubset::new_with_start_shape(vec![0, idx], vec![nt, 1])?;

    // Read data
    let exp_dim_names = Some(vec![
        Some(String::from("time")),
        Some(String::from("country")),
    ]);
    let prior_arr = Array::open(store.clone(), "/prior")?;
    let posterior_arr = Array::open(store.clone(), "/posterior")?;
    for arr in [&prior_arr, &posterior_arr] {
        if (arr.shape() != [nt, nc]) || (*arr.dimension_names() != exp_dim_names) {
            eprintln!("Unexpected shape or dimensions of prior");
            return Result::Err(Box::new(UserError));
        };
    }
    let units = get_attr!(prior_arr, "units");
    let prior2: Array2<f64> = prior_arr.retrieve_array_subset(&subset)?;
    let prior: Vec<f64> = prior2.index_axis(Axis(1), 0).to_vec();

    if get_attr!(posterior_arr, "units") != units {
        eprintln!("Mismatch in units for prior and posterior");
        return Result::Err(Box::new(UserError));
    };
    let posterior2: Array2<f64> = posterior_arr.retrieve_array_subset(&subset)?;
    let posterior: Vec<f64> = posterior2.index_axis(Axis(1), 0).to_vec();

    let pct_arr = Array::open(store.clone(), "/percentile_posterior")?;
    if get_attr!(pct_arr, "units") != units {
        eprintln!("Mismatch in units for posterior percentiles");
        return Result::Err(Box::new(UserError));
    };
    let expected_dims = Some(vec![
        Some("percentile".to_string()),
        Some("time".to_string()),
        Some("country".to_string()),
    ]);
    if (pct_arr.shape() != [2, nt, nc]) || (*pct_arr.dimension_names() != expected_dims) {
        eprintln!("Unexpected shape or dimensions of percentile_posterior");
        return Result::Err(Box::new(UserError));
    };
    let subset = ArraySubset::new_with_start_shape(vec![0, 0, idx], vec![2, nt, 1])?;
    let pct: Array3<f64> = pct_arr.retrieve_array_subset(&subset)?;
    let posterior_lower: Vec<f64> = pct.slice(s![0, .., 0]).to_vec();
    let posterior_upper: Vec<f64> = pct.slice(s![1, .., 0]).to_vec();
    Ok(TimeSeriesData {
        common,
        label: country.to_string(),
        units: units.unwrap_or("unknown".to_string()),
        time,
        bounds: None,
        prior,
        posterior,
        posterior_lower,
        posterior_upper,
    })
}

pub fn get_metadata(base_path: &String) -> Result<Metadata, Box<dyn Error>> {
    let store: ReadableStorage = std::sync::Arc::new(FilesystemStore::new(base_path)?);
    let group = Group::open(store.clone(), "/")?;
    let attrs = group.attributes();
    let model: Vec<String> = from_value(attrs["models"].clone())?;
    let species: Vec<String> = from_value(attrs["species"].clone())?;
    let country: Vec<String> = from_value(attrs["countries"].clone())?;
    let frequency: Vec<String> = from_value(attrs["frequencies"].clone())?;
    let mut model_names: Option<Vec<String>> = None;
    if let Some(var) = attrs.get("model_names") {
        if let Ok(mn) = from_value::<Vec<String>>(var.clone()) {
            if mn.len() == model.len() {
                model_names = Some(mn);
            }
        }
    }
    if model_names == None {
        let mut mn = Vec::<String>::with_capacity(model.len());
        for m in &model {
            mn.push(m.replace("_", " "));
        }
        model_names = Some(mn);
    }
    let mut species_names: Option<Vec<String>> = None;
    if let Some(var) = attrs.get("species_names") {
        if let Ok(mn) = from_value(var.clone()) {
            species_names = mn;
        }
    }
    if species_names == None {
        species_names = Some(species.clone());
    }
    let mut country_names: Option<Vec<String>> = None;
    if let Some(var) = attrs.get("country_names") {
        if let Ok(mn) = from_value(var.clone()) {
            country_names = mn;
        }
    }
    if country_names == None {
        country_names = Some(country.clone());
    }
    let year_start: u64 = from_value(attrs["year_start"].clone())?;
    let year_end: u64 = from_value(attrs["year_end"].clone())?;
    let variable = vec![
        "prior".to_string(),
        "posterior".to_string(),
        "increment".to_string(),
    ];
    Ok(Metadata {
        year_start,
        year_end,
        model,
        model_name: model_names.unwrap(),
        country,
        country_name: country_names.unwrap(),
        species,
        species_name: species_names.unwrap(),
        frequency,
        variable,
    })
}
