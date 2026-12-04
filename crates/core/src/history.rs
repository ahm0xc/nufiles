use std::path::{Path, PathBuf};

/// Back and forward through visited folders, like a browser: a new visit after
/// going back drops the forward entries.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct NavigationHistory {
    paths: Vec<PathBuf>,
    /// `None` only while empty.
    index: Option<usize>,
}

impl NavigationHistory {
    pub fn new() -> Self {
        NavigationHistory::default()
    }

    /// A history standing at `index` of `paths`, clamped into range.
    pub fn from_parts(paths: Vec<PathBuf>, index: usize) -> Self {
        let index = (!paths.is_empty()).then(|| index.min(paths.len() - 1));

        NavigationHistory { paths, index }
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub fn index(&self) -> Option<usize> {
        self.index
    }

    pub fn current(&self) -> Option<&Path> {
        self.index.map(|index| self.paths[index].as_path())
    }

    /// Records a visit to `path`, dropping any forward entries it replaces. A
    /// visit to the folder already current records nothing.
    pub fn push(&mut self, path: PathBuf) {
        if self.current() == Some(path.as_path()) {
            return;
        }

        self.paths.truncate(self.index.map_or(0, |index| index + 1));
        self.paths.push(path);
        self.index = Some(self.paths.len() - 1);
    }

    pub fn can_go_back(&self) -> bool {
        self.index.is_some_and(|index| index > 0)
    }

    pub fn can_go_forward(&self) -> bool {
        self.index.is_some_and(|index| index + 1 < self.paths.len())
    }

    fn target_index(&self, delta: isize) -> Option<usize> {
        let index = self.index?.checked_add_signed(delta)?;

        (index < self.paths.len()).then_some(index)
    }

    /// The path `delta` entries away, or `None` when that would leave the history.
    pub fn target(&self, delta: isize) -> Option<PathBuf> {
        self.target_index(delta)
            .map(|index| self.paths[index].clone())
    }

    /// Moves `delta` entries (⌘[ is -1, ⌘] is 1) and returns the folder to
    /// show, or stays put and returns `None` when that would leave the history.
    pub fn go(&mut self, delta: isize) -> Option<PathBuf> {
        let index = self.target_index(delta)?;

        self.index = Some(index);
        Some(self.paths[index].clone())
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn p(path: &str) -> PathBuf {
        PathBuf::from(path)
    }

    fn history(paths: &[&str], index: usize) -> NavigationHistory {
        NavigationHistory::from_parts(paths.iter().map(|path| p(path)).collect(), index)
    }

    #[test]
    fn records_visits_in_order() {
        let mut history = NavigationHistory::new();

        history.push(p("/a"));
        history.push(p("/a/b"));
        history.push(p("/a/b/c"));

        assert_eq!(history.paths(), [p("/a"), p("/a/b"), p("/a/b/c")]);
        assert_eq!(history.index(), Some(2));
        assert!(history.can_go_back());
        assert!(!history.can_go_forward());
    }

    #[test]
    fn ignores_a_repeat_visit() {
        let mut history = NavigationHistory::new();

        history.push(p("/a"));
        history.push(p("/a"));

        assert_eq!(history.paths(), [p("/a")]);
        assert_eq!(history.index(), Some(0));
    }

    #[test]
    fn a_new_visit_after_going_back_drops_forward_entries() {
        let mut history = history(&["/a", "/a/b", "/a/b/c"], 0);

        history.push(p("/d"));

        assert_eq!(history.paths(), [p("/a"), p("/d")]);
        assert_eq!(history.index(), Some(1));
        assert!(!history.can_go_forward());
    }

    #[test]
    fn steps_back_and_forward_within_the_entries() {
        let history = history(&["/a", "/a/b", "/a/b/c"], 2);

        assert_eq!(history.target(-1), Some(p("/a/b")));
        assert_eq!(history.target(-2), Some(p("/a")));
        assert_eq!(history.target(1), None);
    }

    #[test]
    fn has_nowhere_to_go_while_empty() {
        let history = NavigationHistory::new();

        assert!(!history.can_go_back());
        assert!(!history.can_go_forward());
        assert_eq!(history.target(1), None);
    }

    #[derive(Clone, Debug)]
    enum Step {
        Visit(&'static str),
        Travel(isize),
    }

    fn step() -> impl Strategy<Value = Step> {
        prop_oneof![
            prop::sample::select(vec!["/a", "/b", "/c", "/d"]).prop_map(Step::Visit),
            prop::sample::select(vec![-1isize, 1]).prop_map(Step::Travel),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(500))]

        #[test]
        fn behaves_like_a_browser_history(steps in prop::collection::vec(step(), 0..40)) {
            let mut history = NavigationHistory::new();
            let mut back: Vec<PathBuf> = Vec::new();
            let mut forward: Vec<PathBuf> = Vec::new();
            let mut current: Option<PathBuf> = None;

            for next in steps {
                match next {
                    Step::Visit(path) => {
                        history.push(p(path));

                        if current.as_deref() != Some(Path::new(path)) {
                            back.extend(current.take());
                            current = Some(p(path));
                            forward.clear();
                        }
                    }
                    Step::Travel(delta) => {
                        history.go(delta);

                        if delta == -1 && !back.is_empty() {
                            forward.insert(0, current.take().unwrap());
                            current = back.pop();
                        } else if delta == 1 && !forward.is_empty() {
                            back.push(current.take().unwrap());
                            current = Some(forward.remove(0));
                        }
                    }
                }

                let mut expected = back.clone();

                expected.extend(current.clone());
                expected.extend(forward.clone());

                prop_assert_eq!(history.paths(), expected.as_slice());
                prop_assert_eq!(history.index(), current.as_ref().map(|_| back.len()));
                prop_assert_eq!(history.can_go_back(), !back.is_empty());
                prop_assert_eq!(history.can_go_forward(), !forward.is_empty());
                prop_assert_eq!(history.target(0), current.clone());

                for pair in history.paths().windows(2) {
                    prop_assert_ne!(&pair[0], &pair[1]);
                }
            }
        }
    }
}
