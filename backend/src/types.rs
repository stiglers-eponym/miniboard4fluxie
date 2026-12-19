use regex::regex;
use serde::{Serialize, Serializer};

#[derive(Debug, Clone)]
pub struct UserError;

impl std::fmt::Display for UserError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Invalid usage")
    }
}

impl std::error::Error for UserError {}

#[derive(Serialize, Clone)]
pub struct LatLonBounds {
    pub lat_min: f64,
    pub lat_max: f64,
    pub lon_min: f64,
    pub lon_max: f64,
}

#[derive(Serialize)]
pub struct Metadata {
    pub year_start: u64,
    pub year_end: u64,
    pub model: Vec<String>,
    pub model_name: Vec<String>,
    pub country: Vec<String>,
    pub country_name: Vec<String>,
    pub species: Vec<String>,
    pub species_name: Vec<String>,
    pub frequency: Vec<String>,
    pub variable: Vec<String>,
}

#[derive(Clone, PartialEq)]
pub struct Citation(pub String);

impl PartialEq<&str> for Citation {
    fn eq(&self, s: &&str) -> bool {
        self.0 == *s
    }
}

impl Serialize for Citation {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let re = regex!(r"https://([^\s\n]+)");
        let txt = re.replace_all(&self.0, "<a href=\"$0\">$1</a>");
        let re = regex!(r"doi:\s*([0-9a-zA-Z_.-]+/[0-9a-zA-Z_.-]+)");
        let txt = re.replace_all(&txt, "<a href=\"https://doi.org/$1\">doi:$1</a>");
        let txt = regex!(r" *\n *").replace_all(&txt, "<br>");
        serializer.serialize_str(&txt)
    }
}

// TODO: use references and lifetime
#[derive(Serialize)]
pub struct CommonMetadata {
    pub model: String,
    pub model_name: String,
    pub copyright: String,
    pub citation: Citation,
    pub license: String,
    pub color: String,
    pub species: String,
    pub species_name: String,
}

pub struct TimeSeriesData<T> {
    pub common: CommonMetadata,
    pub label: String,
    pub units: String,
    pub bounds: Option<LatLonBounds>,
    pub time: Vec<String>,
    pub prior: Vec<T>,
    pub posterior: Vec<T>,
    pub posterior_lower: Vec<T>,
    pub posterior_upper: Vec<T>,
}

pub struct GridData {
    pub common: CommonMetadata,
    pub time: String,
    pub variable: String,
    pub units: String,
    pub upper_bound: f64,
    pub latitude: Vec<f64>,
    pub longitude: Vec<f64>,
    pub values: ndarray::ArcArray2<f32>,
}
