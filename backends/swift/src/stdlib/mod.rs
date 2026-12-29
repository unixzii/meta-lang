//! Native implementations of imported standard modules.
use std::collections::BTreeSet;

use meta_backend::Writer;

pub(super) fn emit(libraries: &BTreeSet<String>, w: &mut Writer) {
    for (name, source) in [
        ("Concurrency", include_str!("Concurrency.swift")),
        ("JSON", include_str!("JSON.swift")),
        ("SIMD", include_str!("SIMD.swift")),
    ] {
        if libraries.contains(name) {
            w.blank();
            w.line(source);
        }
    }
}
