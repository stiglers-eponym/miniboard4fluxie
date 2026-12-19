# Miniboard4fluxie
Dashboard and test project for visualizing top-down emission estimates.
I write this to learn Rust and some concepts of web development.
But it may still be useful as a light-weight visualization tool.

## Structure
For deployment, the following components are required:
- a web server
- data in zarr format
- a back end for accessing the data
- a front end

This repository contains:
- the Rust sources for the back end (without a web server)
- python scripts for preparing the data
- a static website as example front end

For deployment, you will need to:
- set up a web server
- compile the back end and make it accessible on your server
- prepare the data
- adjust and deploy the front end

## Back end
The back end is a single executable that receives a query string and response with JSON.
Compile the back end from the Rust sources.
The executable expects two environment variables:
- `FLUX_DATA` defines the path to the data (required)
- `QUERY_STRING` is the query string of a GET request (optional)

The back end currently serves five types of requests:
1. Empty request: Respond with general metadata.
2. References information, e.g. `copyright&species=ch4`: Return an array of copyright and citation information for all models for this species.
3. Country time series, e.g. `country=DEU&frequency=yearly&species=ch4&model=ALL`: Return metadata and a list of tracks as required by Plotly for plotting a time series of national total emissions.
4. Location time series, e.g. `lon=5:6&lat=40:41&frequency=yearly&species=ch4&model=ALL`: Return metadata and a list of tracks as required by Plotly for plotting a time series of emissions spatially averaged over the selected rectangle.
5. Map data, e.g. `time=2020&variable=posterior&lon=-20:40&lat=30:70&species=ch4&frequency=yearly&model=ITMS-D_v2026r2`: Return metadata and a track of type heatmap in Plotly.

## Data
The data structure is motivated by the [fluxie](https://github.com/openghg/fluxie) data format.
Data must be available in zarr format using a hierarchical structure:
`MODEL/SPECIES/FREQUENCY/AGGREGATION/VARIABLE`

- `MODEL` is the identifier of one inversion result. It may consist of an inversion system, the transport model, and a version identifier.
- `SPECIES` is the gas of interest, e.g. `ch4`.
- `FREQUENCY` is takes the values `yearly` and `monthly` in the default configuration. Currently, the front end cannot handle other values.
- `AGGREGATION` is the spatial aggregation and can be either `country` or `grid`.
- `VARIABLE` is the variable name, e.g. `prior` or `posterior`.

The python script in `prepare/prepare_zarr.py` prepares the zarr dataset from fluxie input.
It uses a configuration in YAML format, see `prepare/config.yml`.

## Front end
This repository contains an example front end that is a static website (HTML, CSS and JavaScript).

Please note that this is an example and not a template.
If you want to use it, you should adjust the content in `frontend/index.html`.

This front end uses the JavaScript libraries of [Plotly](https://plotly.com/) and [D3](https://d3js.org/).
These libraries are not contained in this repository.
Adjust the sources for these libraries in `frontend/index.html`.

You will also need to adjust the sources defined in the first lines of the JavaScript library `frontend/js/miniboard4fluxie.js`.
