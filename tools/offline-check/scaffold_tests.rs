//! Runs the real project scaffolder of `linda-cli` offline: `error.rs` and
//! `project.rs` only need `std`, so the templates can be generated and inspected
//! where crates.io is unreachable.
//!
//! This is the strong check the CLI's own tests do — they compare the generated
//! files against expected fragments — reduced to what matters for the templates
//! this harness can see: the cache table and the standard auto-configurations
//! depend on the starter list, so both directions are asserted here.

#[path = "../../crates/linda-cli/src/error.rs"]
mod error;

#[path = "../../crates/linda-cli/src/clean_scaffold.rs"]
#[allow(dead_code)]
mod clean_scaffold;

#[path = "../../crates/linda-cli/src/project.rs"]
#[allow(dead_code)]
mod project;

#[cfg(test)]
mod scaffolder {
    use super::project;
    use std::fs;
    use std::path::PathBuf;

    /// A clean directory per test, removed by [`Fixture::drop`].
    struct Fixture {
        root: PathBuf,
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let unique = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "linda-scaffold-{name}-{}-{unique}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).expect("fixture directory");
            Self { root }
        }

        /// The generated project directory; `root` only holds it.
        fn path(&self, relative: &str) -> PathBuf {
            self.root.join("sample-app").join(relative)
        }

        fn read(&self, relative: &str) -> String {
            fs::read_to_string(self.path(relative))
                .unwrap_or_else(|error| panic!("reading {relative}: {error}"))
        }

        /// Scaffolds `sample-app` under the fixture, the way the CLI does: the
        /// destination must not exist yet, only its parent does.
        fn scaffold(&self, starters: &[&str]) {
            let starters = starters
                .iter()
                .map(|starter| starter.to_string())
                .collect::<Vec<_>>();
            project::scaffold_project("sample-app", &self.path(""), &starters)
                .unwrap_or_else(|error| panic!("scaffolding the sample project: {error}"));
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn an_actuator_project_gets_the_cache_table_and_the_standard_set() {
        let fixture = Fixture::new("actuator");
        fixture.scaffold(&["web", "actuator"]);

        let application = fixture.read("application.toml");
        assert!(application.contains("[cache]"), "{application}");
        assert!(
            application.contains("default-ttl = \"30s\""),
            "{application}"
        );
        assert!(application.contains("max-entries = 64"), "{application}");
        assert!(application.contains("[server]"), "{application}");

        let main = fixture.read("src/main.rs");
        assert!(
            main.contains(
                "linda::autoconfigure::apply_all(&linda::autoconfigure::standard(), &context)?;"
            ),
            "{main}"
        );
        // The context has to exist before anything can be applied to it, and the
        // properties are bound before the auto-configurations run.
        let context_at = main.find("ApplicationContext::new").expect("a context");
        let apply_at = main.find("apply_all").expect("the auto-configurations");
        let start_at = main.find("context.start()?").expect("a started context");
        assert!(context_at < apply_at && apply_at < start_at, "{main}");

        let readme = fixture.read("README.md");
        assert!(readme.contains("/actuator/caches"), "{readme}");
        assert!(readme.contains("linda.cache"), "{readme}");
    }

    #[test]
    fn an_actuator_database_project_keeps_both_tables() {
        let fixture = Fixture::new("actuator-mysql");
        fixture.scaffold(&["data-mysql", "actuator-mysql"]);

        let application = fixture.read("application.toml");
        assert!(application.contains("[database]"), "{application}");
        assert!(application.contains("[cache]"), "{application}");
        // Both tables are valid TOML sections at the top level, not nested by the
        // one that came before them.
        assert!(application.contains("\n[cache]\n"), "{application}");
        assert!(application.contains("\n[database]\n"), "{application}");

        let main = fixture.read("src/main.rs");
        assert!(main.contains("MySqlDatabase::connect"), "{main}");
        assert!(main.contains("apply_all"), "{main}");
    }

    #[test]
    fn a_project_without_an_actuator_has_no_context_to_configure() {
        let fixture = Fixture::new("data-only");
        fixture.scaffold(&["data-sqlx"]);

        let application = fixture.read("application.toml");
        assert!(!application.contains("[cache]"), "{application}");
        assert!(application.contains("[database]"), "{application}");

        let main = fixture.read("src/main.rs");
        assert!(!main.contains("apply_all"), "{main}");
        assert!(
            main.contains("LogRegistry::global().apply_environment(&environment)"),
            "{main}"
        );
    }

    #[test]
    fn the_cache_table_is_commented_where_it_would_not_be_read() {
        let fixture = Fixture::new("sweep");
        fixture.scaffold(&["web", "actuator"]);

        // The sweep is opt-in: the generated table teaches the key without
        // scheduling a job that would sweep nothing until the app has caches.
        let application = fixture.read("application.toml");
        let sweeps = application
            .lines()
            .filter(|line| line.contains("sweep-interval"))
            .collect::<Vec<_>>();
        assert_eq!(sweeps.len(), 1, "{application}");
        assert!(sweeps[0].trim_start().starts_with('#'), "{application}");
    }
}
