pub(super) struct Dependencies {
    offsets: Vec<i64>,
    edges: Vec<i64>,
}

impl Dependencies {
    pub(super) fn new() -> Self {
        Self { offsets: vec![0], edges: Vec::new() }
    }

    pub(super) fn add(&mut self, target: usize) {
        self.edges.push(target as i64);
    }

    pub(super) fn end(&self) -> i64 {
        self.edges.len() as i64
    }

    pub(super) fn finish(&mut self) {
        self.offsets.push(self.end());
    }

    pub(super) fn templates(&self, seeds: &[i64]) -> Vec<bool> {
        solve::templates(self, seeds).into_iter().map(|n| n != 0).collect()
    }

    pub(super) fn cycle(&self, ends: &[i64]) -> Option<usize> {
        usize::try_from(solve::cycle(self, ends)).ok()
    }

    pub(super) fn unresolved(&self, unknown: &[i64]) -> Option<usize> {
        usize::try_from(solve::unresolved(self, unknown)).ok()
    }
}

#[cfg(bootstrap)]
use reference as solve;
#[cfg(not(bootstrap))]
use native as solve;

#[cfg(not(bootstrap))]
mod native {
    use std::marker::PhantomData;

    use super::Dependencies;

    // Capacity zero keeps ownership with the caller for the duration of a call.
    #[repr(C)]
    struct View<'a> {
        data: *const i64,
        count: i64,
        capacity: i64,
        lifetime: PhantomData<&'a [i64]>,
    }

    fn view(values: &[i64]) -> View<'_> {
        View { data: values.as_ptr(), count: values.len() as i64, capacity: 0, lifetime: PhantomData }
    }

    unsafe extern "C" {
        fn hl_infer_templates(offsets: View, edges: View, seeds: View, out: *mut i64);
        fn hilen_fn_compiler_recursive_member(offsets: View, edges: View, ends: View) -> i64;
        fn hilen_fn_compiler_unresolved_result(offsets: View, edges: View, unknown: View) -> i64;
    }

    pub(super) fn templates(graph: &Dependencies, seeds: &[i64]) -> Vec<i64> {
        let mut output = vec![0; seeds.len()];
        unsafe {
            hl_infer_templates(view(&graph.offsets), view(&graph.edges), view(seeds), output.as_mut_ptr());
        }
        output
    }

    pub(super) fn cycle(graph: &Dependencies, ends: &[i64]) -> i64 {
        unsafe { hilen_fn_compiler_recursive_member(view(&graph.offsets), view(&graph.edges), view(ends)) }
    }

    pub(super) fn unresolved(graph: &Dependencies, unknown: &[i64]) -> i64 {
        unsafe { hilen_fn_compiler_unresolved_result(view(&graph.offsets), view(&graph.edges), view(unknown)) }
    }
}

#[cfg(any(test, bootstrap))]
mod reference {
    use super::Dependencies;

    impl Dependencies {
        fn targets(&self, owner: usize) -> impl Iterator<Item = usize> + '_ {
            self.edges[self.offsets[owner] as usize..self.offsets[owner + 1] as usize]
                .iter().map(|&i| i as usize)
        }

        fn reaches(&self, owner: usize, target: usize, seen: &mut [bool]) -> bool {
            if owner == target { return true; }
            if seen[owner] { return false; }
            seen[owner] = true;
            self.targets(owner).any(|i| self.reaches(i, target, seen))
        }
    }

    pub(super) fn templates(graph: &Dependencies, seeds: &[i64]) -> Vec<i64> {
        let mut found = seeds.to_vec();
        loop {
            let mut grew = false;
            for owner in 0..found.len() {
                if found[owner] == 0 && graph.targets(owner).any(|i| found[i] != 0) {
                    found[owner] = 1;
                    grew = true;
                }
            }
            if !grew { return found; }
        }
    }

    pub(super) fn cycle(graph: &Dependencies, ends: &[i64]) -> i64 {
        for (index, &end) in ends.iter().enumerate() {
            let mut seen = vec![false; ends.len()];
            for edge in graph.offsets[index]..end {
                if graph.reaches(graph.edges[edge as usize] as usize, index, &mut seen) {
                    return edge;
                }
            }
        }
        -1
    }

    pub(super) fn unresolved(graph: &Dependencies, unknown: &[i64]) -> i64 {
        let Some(mut at) = unknown.iter().position(|&n| n != 0) else { return -1 };
        let mut seen = vec![false; unknown.len()];
        while !seen[at] {
            seen[at] = true;
            let Some(next) = graph.targets(at).find(|&n| unknown[n] != 0) else { break };
            at = next;
        }
        at as i64
    }
}

#[cfg(all(test, not(bootstrap)))]
mod tests {
    use super::{Dependencies, native, reference};

    #[test]
    fn three_declarations_with_every_set_of_dependencies() {
        for edges in 0..512 {
            let mut graph = Dependencies::new();
            for node in 0..3 {
                for child in 0..3 {
                    if edges & (1 << (node * 3 + child)) != 0 { graph.add(child); }
                }
                graph.finish();
            }
            let ends = &graph.offsets[1..];
            assert_eq!(native::cycle(&graph, ends), reference::cycle(&graph, ends));
            for bits in 0..8 {
                let seeds = [0, 1, 2].map(|i| i64::from(bits & (1 << i) != 0));
                assert_eq!(native::templates(&graph, &seeds), reference::templates(&graph, &seeds));
                assert_eq!(native::unresolved(&graph, &seeds), reference::unresolved(&graph, &seeds));
            }
        }
    }
}
