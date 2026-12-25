use std::sync::{Mutex, PoisonError};

use super::LibraryError;

type Backlog = (u64, u64);

#[derive(Debug)]
struct Counted {
    stamp: u64,
    recipe: Option<String>,
    backlog: Backlog,
}

#[derive(Debug, Default)]
pub(super) struct KnownBacklog(Mutex<Option<Counted>>);

impl KnownBacklog {
    pub fn or_count(
        &self,
        stamp: u64,
        recipe: Option<&str>,
        count: impl FnOnce() -> Result<Backlog, LibraryError>,
    ) -> Result<Backlog, LibraryError> {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(counted) = known.as_ref()
            && counted.stamp == stamp
            && counted.recipe.as_deref() == recipe
        {
            return Ok(counted.backlog);
        }
        let backlog = count()?;
        *known = Some(Counted {
            stamp,
            recipe: recipe.map(str::to_owned),
            backlog,
        });
        Ok(backlog)
    }
}

#[cfg(test)]
mod tests {
    use super::KnownBacklog;

    #[test]
    fn the_backlog_is_counted_again_only_after_a_change() {
        let known = KnownBacklog::default();
        let mut counts = 0;
        let mut ask = |stamp, recipe| {
            known
                .or_count(stamp, recipe, || {
                    counts += 1;
                    Ok((counts, 9))
                })
                .expect("the backlog")
        };

        assert_eq!(ask(1, None), (1, 9));
        assert_eq!(ask(1, None), (1, 9));
        assert_eq!(ask(2, None), (2, 9));
        assert_eq!(ask(2, Some("eng")), (3, 9));
        assert_eq!(ask(2, Some("eng")), (3, 9));
        assert_eq!(ask(2, Some("fra")), (4, 9));
    }
}
