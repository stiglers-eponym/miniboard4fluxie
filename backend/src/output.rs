use ndarray_stats::{Quantile1dExt, interpolate::Nearest};
use noisy_float::types::{n32, n64};
use regex::regex;
use serde::Serialize;
use serde_json::to_string;
use std::error::Error;

use crate::types::{
    Citation, CommonMetadata, GridData, LatLonBounds, Metadata, TimeSeriesData, UserError,
};

#[derive(Serialize)]
struct SeriesAnswerMeta {
    pub label: String,
    pub units: String,
    pub bounds: Option<LatLonBounds>,
    pub copyright: String,
    pub citation: Citation,
    pub license: String,
}

#[derive(Serialize)]
struct GridAnswerMeta {
    pub time: String,
    pub species: String,
    pub species_name: String,
    pub units: String,
    pub variable: String,
    pub model: String,
    pub copyright: String,
    pub citation: Citation,
    pub license: String,
}

fn format_units(txt: &String) -> String {
    let re = regex!("[+-]?[0-9]+");
    re.replace_all(txt, "<sup>$0</sup>").to_string()
}

pub fn print_metadata(data: Metadata) -> Result<(), Box<dyn Error>> {
    println!("Content-type: text/json\n");
    println!("{}", to_string(&data)?);
    Ok(())
}

pub fn print_all_metadata(data: Vec<CommonMetadata>) -> Result<(), Box<dyn Error>> {
    println!("Content-type: text/json\n");
    println!("{}", to_string(&data)?);
    Ok(())
}

pub trait NumFmt: std::fmt::Display + std::fmt::LowerExp {
    fn fmt_compact(&self) -> String;
}
impl NumFmt for &f64 {
    fn fmt_compact(&self) -> String {
        let a = (**self).abs();
        if a >= 100.0 || a < 0.1 {
            format!("{:.3e}", **self)
        } else if a >= 10.0 {
            format!("{:.3}", **self)
        } else if a >= 1.0 {
            format!("{:.4}", **self)
        } else {
            format!("{:.5}", **self)
        }
    }
}
impl NumFmt for &f32 {
    fn fmt_compact(&self) -> String {
        let a = (**self).abs();
        if a >= 100.0_f32 || a < 0.1_f32 {
            format!("{:.2e}", **self)
        } else if a >= 10.0_f32 {
            format!("{:.2}", **self)
        } else if a >= 1.0_f32 {
            format!("{:.3}", **self)
        } else {
            format!("{:.4}", **self)
        }
    }
}

fn serialize_iter<I: Iterator<Item: NumFmt>>(mut iter: I) -> String {
    let Some(x) = iter.next() else {
        return "[]".to_string();
    };
    let mut s = "[".to_string();
    s += &x.fmt_compact();
    loop {
        let Some(x) = iter.next() else {
            break;
        };
        s += ",";
        s += &x.fmt_compact();
    }
    s += "]";
    s
}

pub fn print_all_timeseries_data<T>(data: &Vec<TimeSeriesData<T>>) -> Result<(), Box<dyn Error>>
where
    for<'a> &'a T: NumFmt,
{
    println!("Content-type: text/json\n");
    let Some(first) = data.first() else {
        println!("{{}}");
        return Result::Err(Box::new(UserError));
    };
    let meta = SeriesAnswerMeta {
        label: first.label.clone(),
        units: format_units(&first.units),
        bounds: first.bounds.clone(),
        copyright: "".to_string(),
        citation: Citation("".to_string()),
        license: "".to_string(),
    };
    println!("{{\n\"meta\":\n{0},\n\"data\":\n[", to_string(&meta)?);
    let mut iter = data.iter();
    if let Some(model_data) = iter.next() {
        print_timeseries_data(model_data, false)?;
        loop {
            let Some(model_data) = iter.next() else {
                break;
            };
            println!(",");
            print_timeseries_data(model_data, false)?;
        }
    }
    println!("]\n}}");
    Ok(())
}

pub fn print_single_timeseries_data<T>(data: &TimeSeriesData<T>) -> Result<(), Box<dyn Error>>
where
    for<'a> &'a T: NumFmt,
{
    println!("Content-type: text/json\n");
    let meta = SeriesAnswerMeta {
        label: data.label.clone(),
        units: format_units(&data.units),
        bounds: data.bounds.clone(),
        copyright: data.common.copyright.clone(),
        citation: data.common.citation.clone(),
        license: data.common.license.clone(),
    };
    println!("{{\n\"meta\":\n{0},\n\"data\":\n[", to_string(&meta)?);
    print_timeseries_data(data, true)?;
    println!("]\n}}");
    Ok(())
}

fn print_timeseries_data<T>(
    data: &TimeSeriesData<T>,
    is_single_series: bool,
) -> Result<(), Box<dyn Error>>
where
    for<'a> &'a T: NumFmt,
{
    let xstr = to_string(&data.time)?;
    let model = &data.common.model;
    let model_name = &data.common.model_name;
    let color = &data.common.color;
    let legend_str = if is_single_series {
        "".to_string()
    } else {
        format!("\n\"legendgroup\": \"{model}\",")
    };
    let visible_str = if is_single_series || model.contains("ITMS") {
        ""
    } else {
        "\n\"visible\": \"legendonly\","
    };
    println!(
        r#"{{
"name": "lower bound",
"showlegend": false,{legend_str}{visible_str}
"line": {{"color": "transparent"}},
"x": {xstr},
"y": {0}
}},"#,
        serialize_iter(data.posterior_lower.iter())
    );
    let uncert_name = if is_single_series {
        "posterior uncertainty"
    } else {
        "upper bound"
    };
    println!(
        r#"{{
"name": "{uncert_name}",
"showlegend": {is_single_series},{legend_str}{visible_str}
"fill": "tonextx",
"fillcolor": "{color}30",
"line": {{"color": "transparent"}},
"x": {xstr},
"y": {0}
}},"#,
        serialize_iter(data.posterior_upper.iter())
    );
    println!(
        r#"{{
"name": "Prior",{legend_str}{visible_str}
"line": {{"color": "{color}", "dash": "dash"}},
"x": {xstr},
"y": {0}
}},"#,
        serialize_iter(data.prior.iter())
    );
    println!(
        r#"{{
"name": "Posterior",{legend_str}{visible_str}
"legendgrouptitle": {{"text": "{model_name}"}},
"line": {{"color": "{color}"}},
"x": {xstr},
"y": {0}
}}"#,
        serialize_iter(data.posterior.iter())
    );
    Ok(())
}

pub fn print_grid_data(data: GridData) -> Result<(), Box<dyn Error>> {
    println!("Content-type: text/json\n");
    let meta = GridAnswerMeta {
        time: data.time.clone(),
        species: data.common.species,
        species_name: data.common.species_name,
        units: format_units(&data.units),
        variable: data.variable.clone(),
        model: data.common.model,
        copyright: data.common.copyright,
        citation: data.common.citation,
        license: data.common.license,
    };
    println!("{{\n\"meta\":\n{0},\n\"data\":\n[", to_string(&meta)?);
    println!(
        r#"{{
"type": "heatmap",
"hovertemplate": "%{{z}} {0} at %{{y}}°N, %{{x}}°E",
"colorbar": {{"thickness": 20, "title": {{"text": "{0}"}}}},"#,
        format_units(&data.units)
    );
    let mut upper = data.upper_bound;
    if upper == 0.0 {
        let mut arr_copy = data.values.flatten().mapv_into_any(|x| n32(x.abs()));
        if let Ok(bound) = arr_copy.quantile_mut(n64(0.995), &Nearest) {
            upper = f64::from(bound);
        }
    } else if data.variable == "increment" {
        upper /= 2.0;
    }
    if data.variable == "increment" {
        println!(
            "\"colorscale\": \"RdBu\",\n\"zmin\": {0},\n\"zmax\": {1},",
            -upper, upper
        );
    } else {
        println!(
            "\"colorscale\": \"Viridis\",\n\"zmin\": 0,\n\"zmax\": {0},",
            upper
        );
    }
    println!(r#""name": "{0} at {1}","#, data.variable, data.time);
    println!(r#""x": {0},"#, serialize_iter(data.longitude.iter()));
    println!(r#""y": {0},"#, serialize_iter(data.latitude.iter()));
    println!(r#""z": ["#);
    let mut i: isize = data.latitude.len().try_into().unwrap();
    for row in data.values.axis_iter(ndarray::Axis(0)) {
        print!("{}", serialize_iter(row.iter()));
        i -= 1;
        if i > 0 {
            println!(",");
        }
    }
    println!("\n]\n}}\n]\n}}");
    Ok(())
}
