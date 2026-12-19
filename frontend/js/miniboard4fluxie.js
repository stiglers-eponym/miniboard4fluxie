"use strict";

const backend = "/cgi/miniboard4fluxie";
const coastline_source = "/js/coastlines.json";
const dlat = 0.5, dlon = 0.7;


/** Sanitizer for HTML from server (to avoid XSS) */
let sanitizer = null;
try {
  sanitizer = new Sanitizer({elements: ["p", "span", "a", "abbr", "br"]});
} catch {}

function setSanitizedHtml(element, content) {
  /** Most basic XSS protection: remove all tags and only use text content.
    * Full support is only available on browsers that support setHTML. */
  try {
    element.setHTML(content, sanitizer);
  } catch {
    element.textContent = content.replace(/<[^<>]+>/g, " ");
  }
}



/** Generic plotting class. */
class MyPlot {
  constructor(id) {
    this.id = id;
    this.layout = {};
  }

  /** Check if plot exists. */
  has_plot() {
    return document.getElementById(this.id).classList.contains("js-plotly-plot");
  }

  /** Adjust colors in layout to light/dark theme. */
  update_colors() {
    const style = window.getComputedStyle(document.body);
    const bg_color = style.getPropertyValue("--bg"),
      fg_color = style.getPropertyValue("--fg");
    this.layout.paper_bgcolor = bg_color;
    this.layout.plot_bgcolor = bg_color;
    try {
      this.layout.font.color = fg_color;
    } catch {
      this.layout.font = {color: fg_color};
    }
    try {
      this.layout.xaxis.color = fg_color;
    } catch {
      this.layout.xaxis = {color: fg_color};
    }
    try {
      this.layout.yaxis.color = fg_color;
    } catch {
      this.layout.yaxis = {color: fg_color};
    }
  }

  /** Adjust colors and redraw. */
  update_color_scheme() {
    this.update_colors();
    Plotly.redraw(this.id);
  }
}


/** Plot gridded data on a map. */
class Grid extends MyPlot {
  constructor(id, year_start, year_end) {
    super(id);
    this.year_start = year_start;
    this.year_end = year_end;
    this.layout = {
      title: {},
      autosize: true,
      autorange: false,
      margin: {l: 0, t: 35, r: 20, b: 0},
      xaxis: {scaleanchor: "y", constrain: "domain", visible: false},
      yaxis: {visible: false},
    };
    this.mgrm_trace = {
      x: [],
      y: [],
      hoverinfo: "skip",
      showlegend: false,
      type: "scatter",
      mode: "lines",
      zorder: 100,
      line: {color: "#ff0000"},
    };
    this.sel_time = document.getElementById("sel_time");
    this.sel_time.min = year_start;
    this.sel_time.max = year_end;
    this.sel_time.defaultValue = year_end;
    this.sel_time.value = year_end;
    this.sel_time.addEventListener('change', this.plot.bind(this), false);
    this.sel_grid_model = document.getElementById("sel_grid_model");
    this.sel_grid_freq = document.getElementById("sel_grid_freq");
    this.sel_grid_freq.addEventListener('change', this.update_slider.bind(this), false);
    this.sel_grid_variable = document.getElementById("sel_grid_variable");
    this.sel_grid_variable.value = "posterior";
    this.sel_grid_variable.addEventListener('change', this.plot.bind(this), false);
    this.sel_species = document.getElementById("sel_species");
    this.sel_species.addEventListener('change', this.plot.bind(this), false);
    this.sel_zmax = document.getElementById("sel_zmax");
    this.sel_zmax_units = document.getElementById("sel_zmax_units");
    this.parent_container = document.getElementById("gridbox");
    this.sel_zmax.onchange = (e => {
      let update = {zmax: e.target.value};
      if (this.sel_grid_variable.value == "increment") {
        update.zmin = -e.target.value;
      }
      Plotly.restyle(this.id, update, 1);
    });
    this.sel_grid_model.addEventListener('change', () => {
      this.plot();
      if (this.mgrm.sel_mgrm_model.value != "ALL") {
        this.mgrm.sel_mgrm_model.value = this.sel_grid_model.value;
        this.mgrm.plot();
      }
    }, false);
  }

  /** Request data from server and create the plot when receiving the response. */
  plot() {
    let model = this.sel_grid_model.value,
      species = this.sel_species.value,
      variable = this.sel_grid_variable.value,
      frequency = this.sel_grid_freq.value,
      time = int_to_timestr(this.sel_time.valueAsNumber, frequency);
    return d3.json(
      `${backend}?species=${species}&frequency=${frequency}&time=${time}&variable=${variable}&model=${model}`
    ).then(this.create_plot.bind(this));
  }

  /** Update this.layout based on server response. */
  update_layout(meta, data) {
    this.layout.height = Math.min(600, 0.7 * window.innerHeight + 100, 1.2 * window.innerWidth);
    this.update_colors();
    if (meta.variable == "increment") {
      this.layout.title.text = `Posterior – prior emissions of ${meta.species_name} in ${meta.time}`;
    } else {
      this.layout.title.text = `Total ${meta.variable} ${meta.species_name} emissions in ${meta.time}`;
    }
    if (meta.copyright) {
      this.layout.annotations = [{
        text: `data: © ${meta.copyright}`,
        x: 0.99,
        y: 0.01,
        xanchor: "right",
        xref: "paper",
        yref: "paper",
        showarrow: false,
        font: {color: "#999"},
      }];
    }
    if (this.parent_container.clientWidth < this.layout.height) {
      this.layout.margin.r = 0;
      Object.assign(
        data.colorbar,
        {orientation: "h", y: -0.01, yanchor: "top", ypad: 5}
      );
      data.colorbar.title.side = "right";
    } else {
      this.layout.margin.r = 20;
      Object.assign(
        data.colorbar,
        {orientation: "v", x: 1.01, xpad: 5}
      );
      data.colorbar.title.side = "right";
    }
  }

  /** Update controls (input forms) based on server response. */
  update_controls(meta, data) {
    let time = int_to_timestr(this.sel_time.valueAsNumber, this.sel_grid_freq.value);
    if (meta.time !== time) {
      let time_int = timestr_to_number(meta.time);
      if (time_int > 0) {
        this.sel_time.value = time_int;
      }
    }
    this.sel_zmax.value = data.zmax;
    setSanitizedHtml(this.sel_zmax_units, meta.units);
  }

  /** Create the map plot from server response. */
  create_plot(response) {
    this.update_layout(response.meta, response.data[0]);
    this.update_controls(response.meta, response.data[0]);
    response.data.push(this.mgrm_trace);
    const has_plot = this.has_plot();
    if (!has_plot) {
      let x = response.data[0].x, y = response.data[0].y;
      this.layout.xaxis.range = [x[0], x[x.length-1]];
      this.layout.yaxis.range = [y[0], y[y.length-1]];
    }
    if (this.coastlines !== undefined) {
      response.data.push(this.coastlines);
    }
    Plotly.react(this.id, response.data, this.layout);
    if (!has_plot) {
      document.getElementById(this.id).on("plotly_click", this.handle_click.bind(this));
    }
    if (this.coastlines === undefined) {
      d3.json(coastline_source).then(data => {
        this.coastlines = data;
        Plotly.addTraces(this.id, data, 0);
      });
    }
  }

  /** Update the trace indicating the meteogram location. */
  update_trace(b) {
    this.mgrm_trace.x = [b.lon_min, b.lon_max, b.lon_max, b.lon_min, b.lon_min];
    this.mgrm_trace.y = [b.lat_min, b.lat_min, b.lat_max, b.lat_max, b.lat_min];
    Plotly.redraw(this.id);
  }

  /** Clear the meteogram location trace. */
  clear_trace() {
    this.mgrm_trace.x = [];
    this.mgrm_trace.y = [];
    Plotly.redraw(this.id);
  }

  /** Handle clicks on the map to show meteogram time series. */
  handle_click(data) {
    if ((data.points.length != 1) ||
      ((data.event.name == "MouseEvent") && (data.event.button != 0))) return;
    this.mgrm.update_point(data.points[0]);
  }

  /** Update time slider, required when changing frequency. */
  update_slider() {
    let current = this.sel_time.valueAsNumber;
    if ((current > 10000) && (this.sel_grid_freq.value == "yearly")) {
      this.sel_time.min = this.year_start;
      this.sel_time.value = Math.floor(current / 12);
      this.sel_time.max = this.year_end;
      this.plot();
    } else if ((current < 10000) && (this.sel_grid_freq.value == "monthly")) {
      this.sel_time.max = 12 * this.year_end + 11;
      this.sel_time.value = 12 * current;
      this.sel_time.min = 12 * this.year_start;
      this.plot();
    }
  }
};


/** Plot time series for selected country. */
class Country extends MyPlot {
  constructor(id) {
    super(id);
    this.layout = {
      title: {},
      autosize: true,
      margin: {l: 50, t: 40, r: 5, b: 20},
      xaxis: {},
      yaxis: {
        title: {text: "emissions"},
        autorangeoptions: {minallowed: 0}
      },
    };
    this.sel_country = document.getElementById("sel_country");
    this.sel_country_model = document.getElementById("sel_country_model");
    this.sel_country_freq = document.getElementById("sel_country_freq");
    this.sel_species = document.getElementById("sel_species");
    const plot = this.plot.bind(this);
    this.sel_country.addEventListener('change', plot, false);
    this.sel_country_model.addEventListener('change', plot, false);
    this.sel_country_freq.addEventListener('change', plot, false);
    this.sel_species.addEventListener('change', plot, false);
  }

  /** Request data from server and create the plot when receiving the response. */
  plot() {
    let country_code = this.sel_country.value,
      species = this.sel_species.value,
      model = this.sel_country_model.value,
      freq = this.sel_country_freq.value;
    return d3.json(
      `${backend}?species=${species}&frequency=${freq}&country=${country_code}&model=${model}`
    ).then(this.create_plot.bind(this));
  }

  /** Update this.layout based on server response. */
  update_layout(meta) {
    let country_name = this.sel_country.selectedOptions[0].label,
      model = this.sel_country_model.value,
      species_name = this.sel_species.selectedOptions[0].label;
    this.layout.xaxis = {};
    this.layout.title.text = `Total ${species_name} emissions from ${country_name}`;
    this.layout.height = Math.max(window.innerHeight / 2 - 40, Math.min(window.innerHeight, 400));
    this.update_colors();
    if (window.innerWidth < 600) {
      if (model == "ALL") {
        this.layout.height = Math.min(window.innerHeight, 550);
        this.layout.legend = {orientation: "h", maxheight: 150};
      } else {
        this.layout.legend = {orientation: "h", maxheight: 100};
      }
    } else if (model == "ALL") {
      this.layout.legend = {orientation: "v", maxheight: 1, x: 1, y: 1};
    } else {
      this.layout.legend = {orientation: "h", maxheight: 100};
    }
    this.layout.yaxis.title.text = meta.units;
  }

  /** Create the plot from server response. */
  create_plot(response) {
    this.update_layout(response.meta);
    Plotly.react(this.id, response.data, this.layout);
  }
};


/** Plot a time series at selected location. */
class Mgrm extends MyPlot {
  constructor(id, grid) {
    super(id);
    this.grid = grid;
    this.layout = {
      title: {},
      autosize: true,
      margin: {l: 50, t: 40, r: 5, b: 20},
      xaxis: {},
      yaxis: {
        title: {text: "emissions"},
        autorangeoptions: {minallowed: 0}
      },
    };
    this.mgrm_lat = -100.0;
    this.mgrm_lon = 0.0;
    this.sel_mgrm_model = document.getElementById("sel_mgrm_model");
    this.sel_mgrm_model.addEventListener('change', this.plot.bind(this), false);
    this.sel_mgrm_freq = document.getElementById("sel_mgrm_freq");
    this.sel_mgrm_freq.addEventListener('change', this.plot.bind(this), false);
    this.sel_species = document.getElementById("sel_species");
    this.sel_species.addEventListener('change', this.plot.bind(this), false);
    this.container = document.getElementById(this.id);
    this.placeholder = this.container.children[0];
  }

  /** Request data from server and create the plot when receiving the response. */
  plot() {
    if (this.mgrm_lat < -90.0) {
      this.clear_mgrm();
      return;
    }
    let species = this.sel_species.value,
      model = this.sel_mgrm_model.value,
      freq = this.sel_mgrm_freq.value,
      lat_min = this.mgrm_lat - dlat,
      lat_max = this.mgrm_lat + dlat,
      lon_min = this.mgrm_lon - dlon,
      lon_max = this.mgrm_lon + dlon;
    this.placeholder.remove();
    return d3.json(
      `${backend}?species=${species}&frequency=${freq}&model=${model}&lat=${lat_min}:${lat_max}&lon=${lon_min}:${lon_max}`
    ).then(this.create_plot.bind(this));
  }

  /** Update this.layout based on server response. */
  update_layout(meta) {
    let model = this.sel_mgrm_model.value,
      species_name = this.sel_species.selectedOptions[0].label;
    this.layout.xaxis = {};
    this.layout.title.text = `Mean ${species_name} flux from ${meta.label}`;
    this.update_colors();
    if (window.innerWidth < 600) {
      if (model == "ALL") {
        this.layout.height = Math.min(window.innerHeight, 500);
        this.layout.legend = {orientation: "h", maxheight: 150};
      } else {
        this.layout.height = Math.min(window.innerHeight, 450);
        this.layout.legend = {orientation: "h", maxheight: 100};
      }
    } else {
      this.layout.height = Math.max(document.getElementById(this.id).clientHeight, 350);
      if (model == "ALL") {
        this.layout.legend = {orientation: "v", maxheight: 1, x: 1, y: 1};
      } else {
        this.layout.legend = {orientation: "h", maxheight: 100};
      }
    }
    this.layout.yaxis.title.text = meta.units;
  }

  /** Create the map plot from server response. */
  create_plot(response) {
    this.update_layout(response.meta);
    Plotly.react(this.id, response.data, this.layout);
    this.grid.update_trace(response.meta.bounds);
  }

  /** Update the location. */
  update_point(point) {
    this.mgrm_lon = point.x;
    this.mgrm_lat = point.y;
    this.plot();
  }

  /** Clear meteogram view. */
  clear_mgrm() {
    this.mgrm_lat = -100.0;
    this.grid.clear_trace();
    Plotly.purge(this.id);
    this.container.appendChild(this.placeholder);
  }

  /** Adjust colors and redraw. */
  update_color_scheme() {
    if (this.mgrm_lat > -90.0) {
      super.update_color_scheme();
    }
  }
};


/** Convert slider value (integer) to date string in %Y-%M or %Y format. */
function int_to_timestr(number, frequency) {
  if (frequency == "monthly") {
    let month = number%12+1, year = Math.floor(number/12);
    return `${year}-${month.toString().padStart(2,"0")}`;
  } else {
    return `${number}`;
  }
}

/** Convert date string in %Y-%M or %Y format to slider value (integer).  */
function timestr_to_number(time) {
  let match = time.match("^([0-9]{4})(-([0-9]{2}))?$");
  if (match === null) { return 0; }
  if (match[3] === undefined) { return Number(match[1]); }
  return 12 * Number(match[1]) + Number(match[3]);
}

/** Fill an HTML selector with options. */
function fill_selector(selector, arr, labels) {
  if (labels === undefined) {labels = arr;}
  arr.map((value, i) => {
    let option = document.createElement("option");
    option.text = labels[i];
    option.value = value;
    selector.appendChild(option);
  });
}

/** Fill all HTML selectors with options obtained from server (metadata). */
function fill_all_selectors(metadata) {
  const selector_keys = {
    sel_species: "species",
    sel_country: "country",
    sel_country_model: "model",
    sel_country_freq: "frequency",
    sel_grid_model: "model",
    sel_grid_freq: "frequency",
    sel_grid_variable: "variable",
    sel_mgrm_model: "model",
    sel_mgrm_freq: "frequency",
  };
  let selectors = {};
  for (let key in selector_keys) {
    let sel = document.getElementById(key),
     val = selector_keys[key];
    fill_selector(sel, metadata[val], metadata[`${val}_name`]);
    selectors[key] = sel;
  }
  return selectors;
}

/** Fill the table of references and copyright information. */
function fill_references() {
  let species = document.getElementById("sel_species").value;
  d3.json(`${backend}?copyright&species=${species}`).then(data => {
    let table = document.getElementById("reference_table");
    table.innerHTML = "<tr><th>Dataset</th><th>Copyright/License</th><th>Citation</th></tr>";
    data.forEach(row => {
      if (row.copyright === undefined && row.license === undefined && row.citation === undefined) {
        return;
      }
      let tr = document.createElement("tr");
      let td = document.createElement("td")
      td.innerText = row.model_name;
      tr.appendChild(td);
      td = document.createElement("td")
      if (row.copyright === undefined) { row.copyright = ""; }
      if (row.license === undefined) {
        setSanitizedHtml(td, row.copyright);
      } else if (row.copyright == "") {
        setSanitizedHtml(td, row.license);
      } else {
        setSanitizedHtml(td, `${row.copyright}<br>${row.license}`);
      }
      tr.appendChild(td);
      td = document.createElement("td")
      if (row.citation !== undefined) {
        setSanitizedHtml(td, row.citation);
      }
      tr.appendChild(td);
      table.appendChild(tr);
    });
  });
}


/** Initialize everything with metadata retrieved from server. */
function initialize_plots(metadata) {
  const selectors = fill_all_selectors(metadata);
  let grid = new Grid("plotdiv_grid", metadata.year_start, metadata.year_end),
    country = new Country("plotdiv_country"),
    mgrm = new Mgrm("plotdiv_mgrm", grid);
  grid.mgrm = mgrm;
  selectors.sel_mgrm_model.value = selectors.sel_grid_model.value;
  selectors.sel_species.addEventListener('change', fill_references, false);
  grid.update_slider();
  grid.plot();
  country.plot();
  fill_references();
  document.getElementById("clear_mgrm").onclick = mgrm.clear_mgrm.bind(mgrm);
  document.getElementById("toggle_color_scheme").onclick = toggle_color_scheme;
  if (window.matchMedia) {
    window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', update_color_scheme);
  }

  /** Toggle color scheme (dark, light, auto). */
  function toggle_color_scheme() {
    const switchto = {auto: "dark", dark: "light", light: "auto"};
    document.body.dataset.theme = switchto[document.body.dataset.theme];
    update_color_scheme();
  }

  function update_color_scheme() {
    grid.update_color_scheme();
    country.update_color_scheme();
    mgrm.update_color_scheme();
  }
}

/** Load external libraries and call initialize_plots when ready. */
function initialize() {
  let waiting = true;
  function load() {
    try {
      if (d3 && Plotly && waiting) {
        d3.json(backend).then(initialize_plots);
        waiting = false;
      }
    } catch {}
  }
  for (let scr of document.getElementsByTagName("script")) {
    scr.onload = load;
  }
  load();
}
initialize();
