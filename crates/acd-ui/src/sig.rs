//! Cheap change detection for a [`Project`].
//!
//! Several tabs re-run a study when the project changes, so they need a content signature every
//! frame. Rendering the whole project to a TOML string and hashing it was the dominant per-frame
//! cost on those tabs; streaming the project through serde_json into a hasher avoids the string,
//! the table sorting and the allocation.

use acd_core::project::Project;
use std::hash::Hasher;

struct HashWriter(std::collections::hash_map::DefaultHasher);

impl std::io::Write for HashWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.write(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Hash of everything serialised in the project (floats compared by their printed value).
pub fn project_hash(p: &Project) -> u64 {
    let mut w = HashWriter(std::collections::hash_map::DefaultHasher::new());
    let _ = serde_json::to_writer(&mut w, p);
    w.0.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Project {
        Project::from_toml(include_str!("../../../examples/light_twin_far23.toml")).unwrap()
    }

    #[test]
    fn hash_follows_content() {
        let p = example();
        let mut q = p.clone();
        assert_eq!(project_hash(&p), project_hash(&q));
        q.masses.fuel_reserve_factor += 0.01;
        assert_ne!(project_hash(&p), project_hash(&q));
    }

    /// Prints the cost of the old and new signature; run with `--nocapture`.
    #[test]
    #[ignore]
    fn timing() {
        let p = example();
        let n = 200;
        let t = std::time::Instant::now();
        for _ in 0..n {
            std::hint::black_box(toml::to_string(&p).unwrap_or_default().len());
        }
        let toml_us = t.elapsed().as_secs_f64() * 1e6 / n as f64;
        let t = std::time::Instant::now();
        for _ in 0..n {
            std::hint::black_box(project_hash(&p));
        }
        println!(
            "toml string {toml_us:.0} us, streamed hash {:.0} us",
            t.elapsed().as_secs_f64() * 1e6 / n as f64
        );
    }
}
