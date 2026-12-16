//! Hashable immutable mapping used for YAML mapping-as-key nodes.

use pyo3::basic::CompareOp;
use pyo3::exceptions::{PyKeyError, PyTypeError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyFloat, PyList, PyString, PyTuple};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Immutable, hashable mapping for complex YAML mapping keys.
///
/// Pairs are sorted at construction so equality is order-insensitive (YAML
/// mappings are unordered). This deliberately diverges from Rust [`ozzyyaml::Value`]
/// structural equality, which preserves entry order.
#[pyclass(name = "FrozenMap", module = "ozzyyaml", frozen, unsendable)]
pub struct FrozenMap {
    /// Sorted `(key, value)` pairs; keys/values are already hashable (scalars,
    /// tuples, or nested [`FrozenMap`]).
    pairs: Vec<(Py<PyAny>, Py<PyAny>)>,
}

impl FrozenMap {
    /// Build from already-frozen pairs; sorts for order-insensitive equality.
    pub(crate) fn from_pairs(
        py: Python<'_>,
        mut pairs: Vec<(Py<PyAny>, Py<PyAny>)>,
    ) -> PyResult<Self> {
        pairs.sort_by(|a, b| cmp_frozen(a.0.bind(py), b.0.bind(py)));
        Ok(Self { pairs })
    }

}

#[pymethods]
impl FrozenMap {
    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let mut parts = Vec::with_capacity(self.pairs.len());
        for (k, v) in &self.pairs {
            parts.push(format!("{}: {}", k.bind(py).repr()?, v.bind(py).repr()?));
        }
        Ok(format!("FrozenMap({{{}}})", parts.join(", ")))
    }

    fn __len__(&self) -> usize {
        self.pairs.len()
    }

    fn __contains__(&self, py: Python<'_>, key: &Bound<'_, PyAny>) -> PyResult<bool> {
        for (k, _) in &self.pairs {
            if k.bind(py).eq(key)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn __getitem__(&self, py: Python<'_>, key: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        for (k, v) in &self.pairs {
            if k.bind(py).eq(key)? {
                return Ok(v.clone_ref(py));
            }
        }
        Err(PyKeyError::new_err(key.str()?.to_string()))
    }

    fn keys(&self, py: Python<'_>) -> PyResult<Py<PyList>> {
        let list = PyList::empty(py);
        for (k, _) in &self.pairs {
            list.append(k.clone_ref(py))?;
        }
        Ok(list.unbind())
    }

    fn values(&self, py: Python<'_>) -> PyResult<Py<PyList>> {
        let list = PyList::empty(py);
        for (_, v) in &self.pairs {
            list.append(v.clone_ref(py))?;
        }
        Ok(list.unbind())
    }

    fn items(&self, py: Python<'_>) -> PyResult<Py<PyList>> {
        let list = PyList::empty(py);
        for (k, v) in &self.pairs {
            list.append(PyTuple::new(py, [k.clone_ref(py), v.clone_ref(py)])?)?;
        }
        Ok(list.unbind())
    }

    fn __iter__(slf: PyRef<'_, Self>, py: Python<'_>) -> PyResult<Py<PyAny>> {
        Ok(slf.keys(py)?.into_any())
    }

    fn __hash__(&self, py: Python<'_>) -> PyResult<isize> {
        let mut hasher = DefaultHasher::new();
        for (k, v) in &self.pairs {
            hash_frozen(py, k.bind(py), &mut hasher)?;
            hash_frozen(py, v.bind(py), &mut hasher)?;
        }
        Ok(hasher.finish() as isize)
    }

    fn __richcmp__(
        &self,
        other: &Bound<'_, PyAny>,
        op: CompareOp,
        py: Python<'_>,
    ) -> PyResult<Py<PyAny>> {
        let Ok(other_map) = other.cast::<Self>() else {
            return Ok(py.NotImplemented());
        };
        let other = other_map.get();
        let eq = self.pairs.len() == other.pairs.len()
            && self
                .pairs
                .iter()
                .zip(other.pairs.iter())
                .try_fold(true, |acc, ((ak, av), (bk, bv))| {
                    Ok::<_, PyErr>(
                        acc && ak.bind(py).eq(bk.bind(py))? && av.bind(py).eq(bv.bind(py))?,
                    )
                })?;
        let result = match op {
            CompareOp::Eq => eq,
            CompareOp::Ne => !eq,
            _ => return Ok(py.NotImplemented()),
        };
        Ok(PyBool::new(py, result).as_any().clone().unbind())
    }
}

/// Total order for sorting frozen key material (scalars, tuples, FrozenMap).
fn cmp_frozen(a: &Bound<'_, PyAny>, b: &Bound<'_, PyAny>) -> std::cmp::Ordering {
    match (rank(a), rank(b)) {
        (Ok(ra), Ok(rb)) if ra != rb => ra.cmp(&rb),
        _ => match (a.repr(), b.repr()) {
            (Ok(ar), Ok(br)) => ar.to_string().cmp(&br.to_string()),
            _ => std::cmp::Ordering::Equal,
        },
    }
}

fn rank(obj: &Bound<'_, PyAny>) -> PyResult<u8> {
    if obj.is_none() {
        return Ok(0);
    }
    if obj.is_instance_of::<PyBool>() {
        return Ok(1);
    }
    if obj.extract::<i64>().is_ok() {
        return Ok(2);
    }
    if obj.cast::<PyFloat>().is_ok() {
        return Ok(3);
    }
    if obj.cast::<PyString>().is_ok() {
        return Ok(4);
    }
    if obj.cast::<PyTuple>().is_ok() {
        return Ok(5);
    }
    if obj.cast::<FrozenMap>().is_ok() {
        return Ok(6);
    }
    Ok(7)
}

fn hash_frozen(py: Python<'_>, obj: &Bound<'_, PyAny>, hasher: &mut DefaultHasher) -> PyResult<()> {
    if obj.is_none() {
        0u8.hash(hasher);
        return Ok(());
    }
    if let Ok(b) = obj.extract::<bool>() {
        1u8.hash(hasher);
        b.hash(hasher);
        return Ok(());
    }
    if let Ok(i) = obj.extract::<i64>() {
        2u8.hash(hasher);
        i.hash(hasher);
        return Ok(());
    }
    if let Ok(f) = obj.extract::<f64>() {
        3u8.hash(hasher);
        f.to_bits().hash(hasher);
        return Ok(());
    }
    if let Ok(s) = obj.extract::<String>() {
        4u8.hash(hasher);
        s.hash(hasher);
        return Ok(());
    }
    if let Ok(tup) = obj.cast::<PyTuple>() {
        5u8.hash(hasher);
        tup.len().hash(hasher);
        for item in tup.iter() {
            hash_frozen(py, &item, hasher)?;
        }
        return Ok(());
    }
    if let Ok(fm) = obj.cast::<FrozenMap>() {
        6u8.hash(hasher);
        let fm = fm.get();
        fm.pairs.len().hash(hasher);
        for (k, v) in &fm.pairs {
            hash_frozen(py, k.bind(py), hasher)?;
            hash_frozen(py, v.bind(py), hasher)?;
        }
        return Ok(());
    }
    Err(PyTypeError::new_err(format!(
        "unhashable frozen key component: {}",
        obj.get_type().name()?
    )))
}

/// True if `obj` is a [`FrozenMap`] instance.
pub(crate) fn is_frozen_map(obj: &Bound<'_, PyAny>) -> bool {
    obj.cast::<FrozenMap>().is_ok()
}

/// Extract pairs from a [`FrozenMap`] for dump.
pub(crate) fn frozen_map_pairs(obj: &Bound<'_, PyAny>) -> PyResult<Vec<(Py<PyAny>, Py<PyAny>)>> {
    let fm = obj.cast::<FrozenMap>()?;
    let py = obj.py();
    Ok(fm
        .get()
        .pairs
        .iter()
        .map(|(k, v)| (k.clone_ref(py), v.clone_ref(py)))
        .collect())
}

/// Build a [`FrozenMap`] Py object from already-hashable pairs.
pub(crate) fn frozen_map_from_pair_objs(
    py: Python<'_>,
    pairs: Vec<(Py<PyAny>, Py<PyAny>)>,
) -> PyResult<Py<PyAny>> {
    let fm = FrozenMap::from_pairs(py, pairs)?;
    Ok(Py::new(py, fm)?.into_any())
}
