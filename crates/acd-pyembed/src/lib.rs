//! In-process OpenMDAO engine for platforms that cannot spawn a Python child (iOS/iPadOS).
//!
//! `run_request` takes the same JSON request the subprocess bridge in `acd-mdo` writes to
//! `python -m acd_mdo --stdin` and returns the same JSON result, but runs it inside an embedded CPython.
//! Without the `embed` feature the functions return an error, so the crate builds anywhere.

use std::path::Path;

#[cfg(feature = "embed")]
mod imp {
    use pyo3::prelude::*;
    use std::ffi::CString;
    use std::path::Path;

    const SHIM: &str = include_str!("shim.py");

    fn module(py: Python<'_>) -> PyResult<Bound<'_, pyo3::types::PyModule>> {
        pyo3::types::PyModule::from_code(
            py,
            &CString::new(SHIM).expect("shim has no NUL"),
            c"acd_pyembed_shim.py",
            c"acd_pyembed_shim",
        )
    }

    fn call(func: &str, args: impl for<'py> pyo3::call::PyCallArgs<'py>) -> Result<String, String> {
        Python::attach(|py| {
            let m = module(py)?;
            m.getattr(func)?.call1(args)?.extract::<String>()
        })
        .map_err(|e: PyErr| e.to_string())
    }

    pub fn run_request(engine_dir: &Path, request_json: &str) -> Result<String, String> {
        call(
            "run_request",
            (request_json, engine_dir.to_string_lossy().into_owned()),
        )
    }

    pub fn versions() -> Result<String, String> {
        call("versions", ())
    }
}

#[cfg(not(feature = "embed"))]
mod imp {
    use std::path::Path;
    const OFF: &str = "acd-pyembed was built without the `embed` feature";
    pub fn run_request(_: &Path, _: &str) -> Result<String, String> {
        Err(OFF.into())
    }
    pub fn versions() -> Result<String, String> {
        Err(OFF.into())
    }
}

/// True when this build links an embedded interpreter.
pub const EMBEDDED: bool = cfg!(feature = "embed");

/// Run one engine request (the JSON `acd-mdo` sends on stdin) in-process. `engine_dir` is the directory that
/// contains the `acd_mdo` package (the repo's `python/`, or the app bundle's copy on iOS). Returns the result JSON;
/// engine errors come back as `{"error": ...}` exactly like the subprocess path.
pub fn run_request(engine_dir: &Path, request_json: &str) -> Result<String, String> {
    imp::run_request(engine_dir, request_json)
}

/// Python, NumPy, SciPy and OpenMDAO versions seen by the embedded interpreter, as JSON.
pub fn versions() -> Result<String, String> {
    imp::versions()
}

/// The C entry point an iOS host (Swift/ObjC) calls: returns a malloc-free leaked C string, free it with
/// `acd_pyembed_free`. Never panics across the boundary.
#[no_mangle]
/// # Safety
/// Both pointers must be valid NUL-terminated strings.
pub unsafe extern "C" fn acd_pyembed_run(
    engine_dir: *const std::os::raw::c_char,
    request_json: *const std::os::raw::c_char,
) -> *mut std::os::raw::c_char {
    use std::ffi::{CStr, CString};
    let out = std::panic::catch_unwind(|| {
        let (d, r) = unsafe {
            (
                CStr::from_ptr(engine_dir).to_string_lossy().into_owned(),
                CStr::from_ptr(request_json).to_string_lossy().into_owned(),
            )
        };
        match run_request(Path::new(&d), &r) {
            Ok(s) => s,
            Err(e) => serde_json::json!({ "error": e }).to_string(),
        }
    })
    .unwrap_or_else(|_| r#"{"error":"panic in acd-pyembed"}"#.into());
    CString::new(out).unwrap_or_default().into_raw()
}

/// Release a string returned by `acd_pyembed_run`.
#[no_mangle]
/// # Safety
/// `p` must come from `acd_pyembed_run` (or be null) and not be freed twice.
pub unsafe extern "C" fn acd_pyembed_free(p: *mut std::os::raw::c_char) {
    if !p.is_null() {
        drop(unsafe { std::ffi::CString::from_raw(p) });
    }
}
