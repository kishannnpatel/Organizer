//! Travail réparti sur les cœurs du processeur (lecture de fichiers, empreintes, parcours de
//! dossiers), sans dépendance : des fils `std::thread::scope` qui se servent dans une liste
//! commune. Les résultats gardent l'ordre des éléments, quel que soit le fil qui les a faits.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

/// Nombre de fils : les cœurs disponibles, au plus 8 (au-delà, le disque est le facteur
/// limitant et le Mac reste moins réactif).
pub fn workers() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get().clamp(1, 8))
}

/// Comment s'arrêter avant la fin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Stop {
    /// Après cette heure, plus aucun élément n'est commencé.
    pub deadline: Option<Instant>,
    /// Une fois ce nombre de résultats `Some` obtenus, plus aucun élément n'est commencé.
    /// Les éléments sont distribués dans l'ordre : les `limit` premiers résultats (dans
    /// l'ordre des éléments) sont donc exactement ceux d'un parcours un par un.
    pub limit: Option<usize>,
}

/// Applique `f` à chaque élément, sur plusieurs fils. Rend, dans l'ordre des éléments, le
/// résultat de chacun (`None` s'il n'a pas été traité à cause de `stop`), et `true` si
/// tous ont été traités.
pub fn map<T, R, F>(items: &[T], stop: Stop, f: F) -> (Vec<Option<R>>, bool)
where
    T: Sync,
    R: Send,
    F: Fn(&T) -> Option<R> + Sync,
{
    let next = AtomicUsize::new(0);
    let found = AtomicUsize::new(0);
    let cut = AtomicBool::new(false);
    let done: Mutex<Vec<(usize, R)>> = Mutex::new(Vec::new());
    let threads = workers().min(items.len()).max(1);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut local = Vec::new();
                loop {
                    let late = stop.deadline.is_some_and(|d| Instant::now() > d);
                    let enough = stop
                        .limit
                        .is_some_and(|limit| found.load(Ordering::SeqCst) >= limit);
                    if late || enough {
                        cut.store(true, Ordering::SeqCst);
                        break;
                    }
                    let index = next.fetch_add(1, Ordering::SeqCst);
                    let Some(item) = items.get(index) else { break };
                    if let Some(result) = f(item) {
                        found.fetch_add(1, Ordering::SeqCst);
                        local.push((index, result));
                    }
                }
                if let Ok(mut all) = done.lock() {
                    all.extend(local);
                }
            });
        }
    });
    let mut slots: Vec<Option<R>> = (0..items.len()).map(|_| None).collect();
    for (index, result) in done.into_inner().unwrap_or_default() {
        slots[index] = Some(result);
    }
    let complete = !cut.load(Ordering::SeqCst) || next.load(Ordering::SeqCst) >= items.len();
    (slots, complete)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn results_keep_the_order_of_the_items() {
        let items: Vec<u32> = (0..5_000).collect();
        let (out, complete) = map(&items, Stop::default(), |n| (n % 3 == 0).then_some(n * 2));
        assert!(complete);
        let expected: Vec<Option<u32>> = items
            .iter()
            .map(|n| (n % 3 == 0).then_some(n * 2))
            .collect();
        assert_eq!(out, expected);
    }

    #[test]
    fn a_limit_gives_exactly_the_first_matches_in_order() {
        let items: Vec<u32> = (0..10_000).collect();
        for _ in 0..20 {
            let (out, _) = map(
                &items,
                Stop {
                    limit: Some(7),
                    deadline: None,
                },
                |n| (n % 97 == 0).then_some(*n),
            );
            let firsts: Vec<u32> = out.into_iter().flatten().take(7).collect();
            assert_eq!(firsts, vec![0, 97, 194, 291, 388, 485, 582]);
        }
    }

    #[test]
    fn a_passed_deadline_starts_nothing_and_says_so() {
        let items: Vec<u32> = (0..100).collect();
        let past = Instant::now().checked_sub(Duration::from_secs(1));
        let (out, complete) = map(
            &items,
            Stop {
                deadline: past,
                limit: None,
            },
            |n| Some(*n),
        );
        assert!(!complete);
        assert!(out.iter().all(Option::is_none));
        let (_, complete) = map(
            &[] as &[u32],
            Stop {
                deadline: past,
                limit: None,
            },
            |n| Some(*n),
        );
        assert!(complete, "rien à faire : c'est complet");
    }
}
