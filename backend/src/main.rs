use std::collections::HashMap;
use std::error::Error;

use regex::regex;

mod input;
mod output;
mod types;
use crate::input::{
    get_all_common_metadata, get_all_country_data, get_all_meteogram_data, get_country_data,
    get_grid_data, get_metadata, get_meteogram_data,
};
use crate::output::{
    print_all_metadata, print_all_timeseries_data, print_grid_data, print_metadata,
    print_single_timeseries_data,
};
use crate::types::{LatLonBounds, UserError};

fn parse_args() -> Result<HashMap<String, String>, Box<dyn Error>> {
    // 1. Create hash map with generic sanity checks.
    let args = std::env::var("QUERY_STRING").unwrap_or("".to_string());
    let re = regex!(r"^([a-zA-Z]+)(=([a-zA-Z0-9.:_-]*))?$");
    let mut argmap = HashMap::<String, String>::new();
    for sub in args.split("&") {
        if sub.len() == 0 {
            continue;
        }
        let Some(caps) = re.captures(sub) else {
            eprintln!("Skipping invalid argument: {}", sub);
            continue;
        };
        let Some(key) = caps.get(1) else {
            continue;
        };
        if let Some(value) = caps.get(3) {
            argmap.insert(key.as_str().to_string(), value.as_str().to_string());
        } else {
            argmap.insert(key.as_str().to_string(), "1".to_string());
        }
    }
    // 2. Consider specific keys with dedicated sanity checks.
    let re_strict = regex!(r"([a-zA-Z][a-zA-Z0-9]*)?");
    for (key, default) in [
        ("frequency", "yearly"),
        ("variable", "posterior"),
        ("model", "ALL"),
        ("species", "ch4"),
    ] {
        let var = argmap.entry(key.to_string()).or_insert(default.to_string());
        if (var.len() > 64) || !re_strict.is_match(&var) {
            eprintln!("Unexpected {key}");
            return Result::Err(Box::new(UserError));
        }
    }
    Ok(argmap)
}

fn parse_bounds(argmap: &HashMap<String, String>) -> LatLonBounds {
    let re = regex!(r"^([+-]?[0-9]+\.?[0-9]*):([+-]?[0-9]+\.?[0-9]*)$");
    let mut lon_min = -20.0;
    let mut lon_max = 50.0;
    let mut lat_min = 30.0;
    let mut lat_max = 70.0;
    if let Some(lon) = argmap.get("lon") {
        if let Some(caps) = re.captures(lon) {
            let (_, [start, end]) = caps.extract();
            lon_min = start.parse::<f64>().unwrap_or(lon_min);
            lon_max = end.parse::<f64>().unwrap_or(lon_max);
        }
    }
    if let Some(lat) = argmap.get("lat") {
        if let Some(caps) = re.captures(lat) {
            let (_, [start, end]) = caps.extract();
            lat_min = start.parse::<f64>().unwrap_or(lat_min);
            lat_max = end.parse::<f64>().unwrap_or(lat_max);
        }
    }
    LatLonBounds {
        lat_min,
        lat_max,
        lon_min,
        lon_max,
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let argmap = parse_args()?;
    let source = std::env::var("FLUX_DATA").unwrap_or("".to_string());
    if !std::path::Path::new(&source).is_dir() {
        eprintln!("Source directory does not exist: {}", source);
        return Result::Err(Box::new(UserError));
    }
    let species = argmap.get("species").unwrap();
    let frequency = argmap.get("frequency").unwrap();
    let model = argmap.get("model").unwrap();
    if argmap.contains_key("copyright") {
        let data = get_all_common_metadata(&source, &species)?;
        print_all_metadata(data)?;
    } else if let Some(country) = argmap.get("country") {
        if model == "ALL" {
            let data = get_all_country_data(&source, &species, &frequency, &country)?;
            print_all_timeseries_data(&data)?;
        } else {
            let data = get_country_data(&source, &model, &species, &frequency, &country)?;
            print_single_timeseries_data(&data)?;
        }
    } else if let Some(time) = argmap.get("time") {
        let variable = argmap.get("variable").unwrap();
        let bounds = parse_bounds(&argmap);
        let data = get_grid_data(
            &source, &model, &species, &frequency, &variable, &time, &bounds,
        )?;
        print_grid_data(data)?;
    } else if argmap.contains_key("lat") && argmap.contains_key("lon") {
        let bounds = parse_bounds(&argmap);
        if model == "ALL" {
            let data = get_all_meteogram_data(&source, &species, &frequency, &bounds)?;
            print_all_timeseries_data(&data)?;
        } else {
            let data = get_meteogram_data(&source, &model, &species, &frequency, &bounds)?;
            print_single_timeseries_data(&data)?;
        }
    } else {
        let metadata = get_metadata(&source)?;
        print_metadata(metadata)?;
    }
    Ok(())
}
