//! Python bindings for the OpenDefocus renderer: the `opendefocus._native` module that renders
//! `NumPy` arrays on the GPU. Doc comments of items exposed to Python are their Python docstrings,
//! so they use Google style instead of rustdoc sections.

use ndarray::{Array, Array2, Array3, Dimension};
use numpy::{IntoPyArray, PyArray, PyArray2, PyArray3, PyArrayMethods};
use opendefocus::OpenDefocusRenderer;
use opendefocus::datamodel::defocus::DefocusMode;
use opendefocus::datamodel::render::FilterMode;
use opendefocus::datamodel::{Settings, Vector2};
use pyo3::create_exception;
use pyo3::exceptions::PyException;
use pyo3::prelude::*;
use pyo3::types::PyDict;

create_exception!(
    opendefocus,
    Error,
    PyException,
    "Raised when the renderer cannot start, the settings are invalid or a render fails."
);

/// Converts any displayable failure into the module's [`Error`] exception.
fn to_py_err(error: impl std::fmt::Display) -> PyErr {
    Error::new_err(error.to_string())
}

/// GPU renderer for image arrays.
///
/// Creating it initializes the GPU, which takes longer than a render, so create one and reuse
/// it. The GIL is released while it initializes.
///
/// Raises:
///     Error: When no GPU adapter or device can be initialized.
#[pyclass(name = "Renderer", module = "opendefocus", frozen)]
struct PyRenderer {
    /// The renderer that owns the WGPU device.
    renderer: OpenDefocusRenderer,
    /// Name and backend of the GPU adapter.
    device: String,
}

#[pymethods]
impl PyRenderer {
    /// Initializes the GPU device, without holding the GIL.
    ///
    /// Raises:
    ///     Error: When no GPU adapter or device can be initialized.
    #[new]
    fn new(py: Python<'_>) -> PyResult<Self> {
        py.detach(|| {
            let mut settings = Settings::default();
            let renderer =
                pollster::block_on(OpenDefocusRenderer::new(&mut settings)).map_err(to_py_err)?;
            Ok(Self {
                renderer,
                device: settings.render.device_name.unwrap_or_default(),
            })
        })
    }

    /// Name and backend of the GPU adapter the renderer uses, such as "Apple M1 Max - Metal".
    #[getter]
    fn device(&self) -> &str {
        &self.device
    }

    /// Renders `image` and returns the result as a new array.
    ///
    /// The input is not changed. The GIL is released while the GPU renders, and the lens effects
    /// are centred on the image unless `settings` names a centre.
    ///
    /// Args:
    ///     image: Linear, premultiplied RGBA, `float32` with shape (height, width, 4).
    ///     depth: Depth map, `float32` with shape (height, width). Selects depth mode.
    ///     bokeh: Aperture image, `float32` with shape (height, width, channels). Selects it as
    ///         the bokeh shape.
    ///     settings: An `opendefocus.Settings`, or a dict with the settings to change in the
    ///         layout of `default_settings`.
    ///
    /// Returns:
    ///     The rendered image, `float32` with the shape of `image`.
    ///
    /// Raises:
    ///     Error: When a setting is unknown or invalid, an input does not match the image, or
    ///         the render fails.
    ///     TypeError: When an array is not `float32` or has the wrong number of dimensions.
    #[pyo3(signature = (image, depth=None, bokeh=None, settings=None))]
    #[expect(
        clippy::doc_markdown,
        reason = "the Python docstring names exception types in a Google-style Raises section"
    )]
    fn render<'py>(
        &self,
        py: Python<'py>,
        image: &Bound<'py, PyArray3<f32>>,
        depth: Option<&Bound<'py, PyArray2<f32>>>,
        bokeh: Option<&Bound<'py, PyArray3<f32>>>,
        settings: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyArray3<f32>>> {
        let mut settings = match settings {
            Some(overlay) => Settings::from_overlay(to_json(overlay)?).map_err(to_py_err)?,
            None => Settings::default(),
        };
        settings.render.gui = false;
        if depth.is_some() {
            settings.defocus.set_defocus_mode(DefocusMode::Depth);
        }
        if bokeh.is_some() {
            settings.render.filter.set_mode(FilterMode::Image);
        }
        let mut output: Array3<f32> = to_owned(image)?;
        // Lens effects are centred on the image unless the settings name another centre, as in the CLI.
        if settings.render.center == Vector2::default() {
            let (height, width, _) = output.dim();
            settings.render.center = Vector2 {
                x: width as f32 * 0.5,
                y: height as f32 * 0.5,
            };
        }
        let depth: Option<Array2<f32>> = depth.map(to_owned).transpose()?;
        let bokeh: Option<Array3<f32>> = bokeh.map(to_owned).transpose()?;
        py.detach(|| {
            pollster::block_on(
                self.renderer
                    .render(settings, output.view_mut(), depth, bokeh),
            )
        })
        .map_err(to_py_err)?;
        Ok(output.into_pyarray(py))
    }
}

/// Copies a NumPy array into an owned array in standard (C-contiguous) layout, which the renderer
/// uploads directly.
///
/// # Errors
///
/// Raises [`Error`] when the array is mutably borrowed elsewhere.
fn to_owned<D: Dimension>(array: &Bound<'_, PyArray<f32, D>>) -> PyResult<Array<f32, D>> {
    let array = array.try_readonly().map_err(to_py_err)?;
    Ok(array.as_array().as_standard_layout().into_owned())
}

/// Converts settings to JSON through Python's `json` module: a dict as it is, and any other
/// object, such as `opendefocus.Settings`, through its `to_dict` method.
///
/// # Errors
///
/// Raises the Python error when the object is neither a dict nor has `to_dict`, or when it holds
/// values JSON cannot represent.
fn to_json(settings: &Bound<'_, PyAny>) -> PyResult<serde_json::Value> {
    let settings = if settings.is_instance_of::<PyDict>() {
        settings.clone()
    } else {
        settings.call_method0("to_dict")?
    };
    let text: String = settings
        .py()
        .import("json")?
        .call_method1("dumps", (settings,))?
        .extract()?;
    serde_json::from_str(&text).map_err(to_py_err)
}

/// Returns the renderer's default settings.
///
/// Returns:
///     Every setting with its default, as a nested dict in the layout that `Renderer.render` and
///     `Settings.from_dict` take.
///
/// Raises:
///     Error: When the settings cannot be serialized.
#[pyfunction]
fn default_settings(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    let text = serde_json::to_string(&Settings::default()).map_err(to_py_err)?;
    py.import("json")?.call_method1("loads", (text,))
}

/// Native part of the `opendefocus` package: the renderer, the default settings and the error.
#[pymodule(name = "_native")]
fn native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyRenderer>()?;
    m.add_function(wrap_pyfunction!(default_settings, m)?)?;
    m.add("Error", m.py().get_type::<Error>())?;
    Ok(())
}
