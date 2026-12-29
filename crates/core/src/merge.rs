//! One list out of the lists of several accounts.

use crate::search::Query;
use std::cmp::Reverse;
use std::collections::VecDeque;

/// The newest `limit` of all. Each list is newest first. With equal dates the
/// order is that of the lists, and inside a list it stays as it was: the
/// cursor of the window (`Cursor::within` in `dto.rs`) relies on both.
pub fn by_date<T>(lists: Vec<Vec<T>>, date: impl Fn(&T) -> i64, limit: usize) -> Vec<T> {
    let mut all: Vec<T> = lists.into_iter().flatten().collect();
    // A stable sort.
    all.sort_by_key(|row| Reverse(date(row)));
    all.truncate(limit);
    all
}

/// The best of each list, then the second best of each, and so on. For lists
/// whose ranks cannot be compared, as they come from different databases.
pub fn in_turn<T>(lists: Vec<Vec<T>>, limit: usize) -> Vec<T> {
    let mut lists: VecDeque<_> = lists.into_iter().map(Vec::into_iter).collect();
    let mut all = Vec::new();
    while all.len() < limit
        && let Some(mut list) = lists.pop_front()
    {
        if let Some(row) = list.next() {
            all.push(row);
            lists.push_back(list);
        }
    }
    all
}

/// The local hits of `q`: best first, or newest first when the query has no
/// words to rank by.
pub fn hits<T>(q: &Query, lists: Vec<Vec<T>>, date: impl Fn(&T) -> i64, limit: usize) -> Vec<T> {
    match q.fts() {
        Some(_) => in_turn(lists, limit),
        None => by_date(lists, date, limit),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_decide_and_then_the_order_of_the_lists() {
        let lists = vec![
            vec![(9, "a"), (5, "b"), (5, "c")],
            vec![],
            vec![(9, "d"), (7, "e"), (5, "f")],
        ];
        let names = |limit| -> String {
            let rows = by_date(lists.clone(), |r| r.0, limit);
            rows.into_iter().map(|r| r.1).collect()
        };
        assert_eq!(names(10), "adebcf");
        assert_eq!(names(3), "ade");
    }

    #[test]
    fn every_list_gets_its_turn_until_it_is_empty() {
        let lists = vec![vec![1, 2, 3], vec![], vec![10], vec![20, 21]];
        assert_eq!(in_turn(lists.clone(), 10), [1, 10, 20, 2, 21, 3]);
        assert_eq!(in_turn(lists, 4), [1, 10, 20, 2]);
        assert!(in_turn(Vec::<Vec<u8>>::new(), 4).is_empty());
    }
}
