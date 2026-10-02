use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

/// A stable dependency graph used to validate application startup order.
///
/// `add_dependency(component, dependency)` means `dependency` must be started
/// before `component`.
#[derive(Debug, Clone, Default)]
pub struct DependencyGraph {
    edges: BTreeMap<String, BTreeSet<String>>,
}

impl DependencyGraph {
    /// Creates an empty graph.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a node even when it has no dependencies.
    pub fn add_node(&mut self, name: impl Into<String>) {
        self.edges.entry(name.into()).or_default();
    }

    /// Declares that `component` requires `dependency`.
    pub fn add_dependency(
        &mut self,
        component: impl Into<String>,
        dependency: impl Into<String>,
    ) {
        let component = component.into();
        let dependency = dependency.into();
        self.edges.entry(dependency.clone()).or_default();
        self.edges
            .entry(component)
            .or_default()
            .insert(dependency);
    }

    /// Returns all graph nodes in lexical order.
    pub fn nodes(&self) -> Vec<String> {
        self.edges.keys().cloned().collect()
    }

    /// Returns a stable topological order with dependencies first.
    pub fn topological_order(&self) -> Result<Vec<String>, DependencyError> {
        let mut indegree: BTreeMap<String, usize> =
            self.edges.keys().cloned().map(|node| (node, 0)).collect();
        let mut dependents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

        for (component, dependencies) in &self.edges {
            for dependency in dependencies {
                *indegree.entry(component.clone()).or_default() += 1;
                dependents
                    .entry(dependency.clone())
                    .or_default()
                    .insert(component.clone());
            }
        }

        let mut ready: BTreeSet<String> = indegree
            .iter()
            .filter_map(|(node, degree)| (*degree == 0).then_some(node.clone()))
            .collect();
        let mut order = Vec::with_capacity(indegree.len());

        while let Some(node) = ready.pop_first() {
            order.push(node.clone());
            if let Some(children) = dependents.get(&node) {
                for child in children {
                    if let Some(degree) = indegree.get_mut(child) {
                        *degree -= 1;
                        if *degree == 0 {
                            ready.insert(child.clone());
                        }
                    }
                }
            }
        }

        if order.len() == indegree.len() {
            Ok(order)
        } else {
            Err(DependencyError::Cycle(find_cycle(&self.edges)))
        }
    }
}

fn find_cycle(edges: &BTreeMap<String, BTreeSet<String>>) -> Vec<String> {
    fn visit(
        node: &str,
        edges: &BTreeMap<String, BTreeSet<String>>,
        active: &mut Vec<String>,
        completed: &mut BTreeSet<String>,
    ) -> Option<Vec<String>> {
        if let Some(start) = active.iter().position(|entry| entry.as_str() == node) {
            let mut cycle = active[start..].to_vec();
            cycle.push(node.to_owned());
            return Some(cycle);
        }
        if completed.contains(node) {
            return None;
        }
        active.push(node.to_owned());
        if let Some(dependencies) = edges.get(node) {
            for dependency in dependencies {
                if let Some(cycle) = visit(dependency, edges, active, completed) {
                    return Some(cycle);
                }
            }
        }
        active.pop();
        completed.insert(node.to_owned());
        None
    }

    let mut completed = BTreeSet::new();
    for node in edges.keys() {
        if let Some(cycle) = visit(node, edges, &mut Vec::new(), &mut completed) {
            return cycle;
        }
    }
    Vec::new()
}

/// Dependency validation errors.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DependencyError {
    #[error("circular bean dependency detected: {0:?}")]
    Cycle(Vec<String>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_dependencies_before_consumers() {
        let mut graph = DependencyGraph::new();
        graph.add_dependency("controller", "service");
        graph.add_dependency("service", "repository");
        assert_eq!(
            graph.topological_order().expect("acyclic graph"),
            vec![
                String::from("repository"),
                String::from("service"),
                String::from("controller"),
            ]
        );
    }

    #[test]
    fn reports_cycle_path() {
        let mut graph = DependencyGraph::new();
        graph.add_dependency("service", "repository");
        graph.add_dependency("repository", "service");
        let error = graph.topological_order().expect_err("cycle must fail");
        match error {
            DependencyError::Cycle(path) => {
                assert!(path.len() >= 3);
                assert_eq!(path.first(), path.last());
            }
        }
    }
}
