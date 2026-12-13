//! Persistence of test suites under `tests/<name>.yaml`.

use std::path::{Path, PathBuf};

use crate::fsutil::{natural_cmp, read_yaml, validate_name, write_yaml};
use crate::project::Project;
use crate::testing::{TestCase, TestSuite};
use crate::{Error, Result};

pub const TESTS_DIR: &str = "tests";

fn suite_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(TESTS_DIR).join(format!("{name}.yaml"))
}

/// All suites of a project, sorted by name. Unreadable files become warnings.
pub fn load_suites(dir: &Path) -> Result<(Vec<TestSuite>, Vec<String>)> {
    let mut suites = Vec::new();
    let mut warnings = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir.join(TESTS_DIR)) else {
        return Ok((suites, warnings));
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("yaml") {
            continue;
        }
        let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        match read_yaml::<TestSuite>(&path) {
            Ok(mut s) => {
                s.name = name.to_string();
                suites.push(s);
            }
            Err(e) => warnings.push(e.to_string()),
        }
    }
    suites.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    Ok((suites, warnings))
}

impl Project {
    pub fn suite(&self, name: &str) -> Result<&TestSuite> {
        self.test_suites
            .iter()
            .find(|s| s.name == name)
            .ok_or_else(|| Error::NotFound(format!("test suite '{name}'")))
    }

    /// Create or overwrite a suite.
    pub fn save_suite(&mut self, suite: TestSuite) -> Result<()> {
        validate_name(&suite.name)?;
        write_yaml(&suite_path(&self.dir, &suite.name), &suite)?;
        match self.test_suites.iter_mut().find(|s| s.name == suite.name) {
            Some(s) => *s = suite,
            None => {
                self.test_suites.push(suite);
                self.test_suites.sort_by(|a, b| natural_cmp(&a.name, &b.name));
            }
        }
        Ok(())
    }

    pub fn create_suite(&mut self, name: &str) -> Result<TestSuite> {
        validate_name(name)?;
        if self.test_suites.iter().any(|s| s.name.eq_ignore_ascii_case(name)) {
            return Err(Error::Exists(format!("test suite '{name}'")));
        }
        let suite = TestSuite {
            name: name.to_string(),
            ..Default::default()
        };
        self.save_suite(suite.clone())?;
        Ok(suite)
    }

    pub fn rename_suite(&mut self, name: &str, new_name: &str) -> Result<()> {
        validate_name(new_name)?;
        if name == new_name {
            return Ok(());
        }
        if !name.eq_ignore_ascii_case(new_name) && self.test_suites.iter().any(|s| s.name.eq_ignore_ascii_case(new_name)) {
            return Err(Error::Exists(format!("test suite '{new_name}'")));
        }
        let mut suite = self.suite(name)?.clone();
        let (from, to) = (suite_path(&self.dir, name), suite_path(&self.dir, new_name));
        std::fs::rename(&from, &to).map_err(|e| Error::io(&from, e))?;
        self.test_suites.retain(|s| s.name != name);
        suite.name = new_name.to_string();
        self.save_suite(suite)
    }

    pub fn delete_suite(&mut self, name: &str) -> Result<()> {
        let path = suite_path(&self.dir, name);
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| Error::io(&path, e))?;
        }
        let before = self.test_suites.len();
        self.test_suites.retain(|s| s.name != name);
        if before == self.test_suites.len() {
            return Err(Error::NotFound(format!("test suite '{name}'")));
        }
        Ok(())
    }

    /// Apply `f` to every test case; suites where it returned true are saved.
    pub(crate) fn update_test_cases(&mut self, mut f: impl FnMut(&mut TestCase) -> bool) -> Result<()> {
        let mut changed = Vec::new();
        for s in &mut self.test_suites {
            let mut any = false;
            for c in &mut s.cases {
                any |= f(c);
            }
            if any {
                changed.push(s.clone());
            }
        }
        for s in changed {
            write_yaml(&suite_path(&self.dir, &s.name), &s)?;
        }
        Ok(())
    }
}

impl Project {
    /// The request a test case sends: the referenced request, with the case's own body
    /// when it has a suite-specific copy. Returns it with the request's extraction rules.
    pub fn case_request(&self, case: &TestCase) -> Result<crate::project::Request> {
        let mut r = self.request(&case.service, &case.operation, &case.request)?.clone();
        if let Some(body) = &case.body {
            r.body = body.clone();
            // The copy replaces every variant, including environment-specific bodies.
            r.env_bodies.clear();
        }
        Ok(r)
    }

    /// Prepare a test case for sending in `environment`.
    pub fn prepare_case(
        &self,
        case: &TestCase,
        environment: Option<&str>,
    ) -> Result<(crate::PreparedRequest, Vec<crate::extract::Extractor>)> {
        let r = self.case_request(case)?;
        let prepared = self.prepare(&case.service, &case.operation, environment, &r)?;
        Ok((prepared, r.settings.extract))
    }

    /// Variables a case's conditions see: the same as its request when sent (project,
    /// environment, values taken from earlier responses, request variables).
    pub fn case_variables(&self, case: &TestCase, environment: Option<&str>) -> std::collections::BTreeMap<String, String> {
        let r = self.case_request(case).ok();
        self.variables(environment, r.as_ref())
    }

    /// Whether the request changed since the case's body was copied from it.
    pub fn case_source_changed(&self, case: &TestCase) -> bool {
        match (&case.body, &case.copied_from) {
            (Some(_), Some(original)) => self
                .request(&case.service, &case.operation, &case.request)
                .is_ok_and(|r| &r.body != original),
            _ => false,
        }
    }
}
