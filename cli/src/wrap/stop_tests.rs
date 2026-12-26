//! Tests of the process tree that a stop of `coor wrap --headless` ends (stop.rs, NeoTech/agent-swarm#678).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::imp::{rows, Tree};

fn pids(tree: &Tree) -> Vec<i32> {
    tree.0.keys().copied().collect()
}

#[test]
fn the_table_has_no_zombie_no_init_and_no_bad_line() {
    let text = "    1     0     1 Ss\n  50     1    50 Ss+\n 51 50 50 Z+\nps: bad\n 52 50 52 S\n";
    let pids: Vec<i32> = rows(text).iter().map(|row| row.pid).collect();
    assert_eq!(pids, [50, 52]);
}

#[test]
fn the_tree_has_children_of_other_groups_and_nothing_else() {
    // 50 is the tool; 60 is a job in its own group with the child 61; 62 lost
    // its parent and is in the group of 60; 70 and 71 are not of the tool.
    let text = "61 60 60 S\n50 40 50 S\n60 50 60 S\n62 1 60 S\n70 1 70 S\n71 40 40 S\n40 1 40 S\n";
    let mut tree = Tree::default();
    tree.look(50, &rows(text));
    assert_eq!(pids(&tree), [50, 60, 61, 62]);
}

#[test]
fn a_process_that_loses_its_parent_stays_until_it_ends() {
    let mut tree = Tree::default();
    tree.look(50, &rows("50 40 50 S\n60 50 60 S\n61 60 61 S\n"));
    // The tool and 60 ended.
    tree.look(50, &rows("61 1 61 S\n"));
    assert_eq!(pids(&tree), [61]);
    // A new process has the old id and a different group.
    tree.look(50, &rows("61 1 90 S\n"));
    assert!(tree.0.is_empty());
}
