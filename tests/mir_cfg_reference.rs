//! Independent, set-based reference checks on dense, canonically stored MIR CFGs.

use shahin::mir::{BasicBlock, Constant, MirFunction, Operand, Terminator};
use shahin::mir_cfg::MirCfg;
use shahin::type_id::make_compiler_type_id;
use std::collections::{BTreeMap, BTreeSet};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

type Set = BTreeSet<usize>;
type Graph = Vec<Set>;

fn set(nodes: impl IntoIterator<Item = usize>) -> Set {
    nodes.into_iter().collect()
}

fn mir(graph: &[Set], entry: usize) -> MirFunction {
    let mut function = MirFunction::new();
    function.entry = entry;
    function.blocks = graph
        .iter()
        .enumerate()
        .map(|(id, successors)| {
            let mut block = BasicBlock::new(id);
            let targets: Vec<_> = successors.iter().copied().collect();
            block.terminator = match targets.as_slice() {
                [] => Terminator::Return { value: None },
                [target] => Terminator::Goto(*target),
                _ => Terminator::SwitchInt {
                    discr: Operand::Constant(make_compiler_type_id(0), Constant::Int(0)),
                    targets: targets[..targets.len() - 1]
                        .iter()
                        .enumerate()
                        .map(|(value, &target)| (value as i64, target))
                        .collect(),
                    otherwise: *targets.last().unwrap(),
                },
            };
            block
        })
        .collect();
    function
}

// Reachability is a set fixed point, not the implementation's DFS/RPO traversal.
fn reachable(graph: &[Set], entry: usize, removed: Option<usize>) -> Set {
    if entry >= graph.len() || removed == Some(entry) {
        return Set::new();
    }
    let mut reached = set([entry]);
    loop {
        let mut next = reached.clone();
        for &block in &reached {
            next.extend(graph[block].iter().copied().filter(|&b| removed != Some(b)));
        }
        if next == reached {
            return reached;
        }
        reached = next;
    }
}

struct Reference {
    reachable: Set,
    preds: Graph,
    idom: BTreeMap<usize, usize>,
    frontier: Graph,
    loops: BTreeMap<usize, Set>,
}

fn reference(graph: &[Set], entry: usize) -> Reference {
    let n = graph.len();
    let reached = reachable(graph, entry, None);
    let mut preds = vec![Set::new(); n];
    for (from, successors) in graph.iter().enumerate() {
        for &to in successors {
            preds[to].insert(from);
        }
    }
    let mut dom: Graph = (0..n)
        .map(|b| {
            if !reached.contains(&b) {
                Set::new()
            } else if b == entry {
                set([entry])
            } else {
                reached.clone()
            }
        })
        .collect();
    loop {
        let mut next = dom.clone();
        for &b in reached.iter().filter(|&&b| b != entry) {
            let mut intersection = reached.clone();
            for &p in preds[b].intersection(&reached) {
                intersection = intersection.intersection(&dom[p]).copied().collect();
            }
            intersection.insert(b);
            next[b] = intersection;
        }
        if next == dom {
            break;
        }
        dom = next;
    }
    // A second, path-based characterization independently checks every dominator.
    let deleted: Graph = (0..n).map(|d| reachable(graph, entry, Some(d))).collect();
    for b in 0..n {
        let by_deletion = set((0..n).filter(|&d| reached.contains(&b) && !deleted[d].contains(&b)));
        assert_eq!(
            dom[b], by_deletion,
            "oracle disagreement: entry={entry}, graph={graph:?}"
        );
    }
    let mut idom = BTreeMap::new();
    for &b in &reached {
        if b == entry {
            idom.insert(b, b);
            continue;
        }
        // The immediate dominator is dominated by every other strict dominator;
        // block labels and traversal ranks play no role in this selection.
        let candidates: Vec<_> = dom[b]
            .iter()
            .copied()
            .filter(|&d| {
                d != b
                    && dom[b]
                        .iter()
                        .all(|&other| other == b || dom[d].contains(&other))
            })
            .collect();
        assert_eq!(
            candidates.len(),
            1,
            "oracle idom: entry={entry}, graph={graph:?}"
        );
        idom.insert(b, candidates[0]);
    }
    let mut frontier = vec![Set::new(); n];
    for &x in &reached {
        for &y in &reached {
            if (x == y || !dom[y].contains(&x))
                && preds[y]
                    .intersection(&reached)
                    .any(|&p| dom[p].contains(&x))
            {
                frontier[x].insert(y);
            }
        }
    }
    let mut loops: BTreeMap<usize, Set> = BTreeMap::new();
    for &tail in &reached {
        for &header in &graph[tail] {
            if !dom[tail].contains(&header) {
                continue;
            }
            let mut body = set([header, tail]);
            loop {
                let mut next = body.clone();
                for &b in body.iter().filter(|&&b| b != header) {
                    next.extend(preds[b].intersection(&reached).copied());
                }
                if next == body {
                    break;
                }
                body = next;
            }
            loops.entry(header).or_default().extend(body);
        }
    }
    Reference {
        reachable: reached,
        preds,
        idom,
        frontier,
        loops,
    }
}

fn innermost(loops: &BTreeMap<usize, Set>, block: usize) -> Option<usize> {
    let minimal: Vec<_> = loops
        .iter()
        .filter(|(_, body)| {
            body.contains(&block)
                && !loops
                    .values()
                    .any(|other| other.contains(&block) && other != *body && other.is_subset(body))
        })
        .map(|(&header, _)| header)
        .collect();
    if minimal.len() == 1 {
        Some(minimal[0])
    } else {
        None
    }
}

fn assert_cfg(graph: &[Set], entry: usize) {
    let expected = reference(graph, entry);
    let cfg = MirCfg::build(&mir(graph, entry));
    let n = graph.len();
    assert_eq!(cfg.entry, entry);
    assert_eq!(
        set(cfg.reachable.iter().copied()),
        expected.reachable,
        "reachable: entry={entry}, graph={graph:?}"
    );
    assert_eq!(cfg.succs.len(), n);
    assert_eq!(cfg.preds.len(), n);
    for b in 0..n {
        assert_eq!(set(cfg.succs[&b].iter().copied()), graph[b]);
        assert_eq!(set(cfg.preds[&b].iter().copied()), expected.preds[b]);
    }
    let idom: BTreeMap<_, _> = cfg.idom.iter().map(|(&b, &p)| (b, p)).collect();
    assert_eq!(idom, expected.idom, "idom: entry={entry}, graph={graph:?}");
    let mut children = BTreeSet::new();
    for (&parent, blocks) in &cfg.dom_children {
        assert!(parent < n);
        for &child in blocks {
            assert!(
                children.insert((parent, child)),
                "duplicate dominator child"
            );
        }
    }
    let expected_children: BTreeSet<_> = expected
        .idom
        .iter()
        .filter(|(b, p)| b != p)
        .map(|(&b, &p)| (p, b))
        .collect();
    assert_eq!(
        children, expected_children,
        "dom_children: entry={entry}, graph={graph:?}"
    );
    assert!(cfg.dom_frontier.keys().all(|&b| b < n));
    let frontier: Graph = (0..n)
        .map(|b| {
            cfg.dom_frontier
                .get(&b)
                .map(|nodes| set(nodes.iter().copied()))
                .unwrap_or_default()
        })
        .collect();
    assert_eq!(
        frontier, expected.frontier,
        "frontier: entry={entry}, graph={graph:?}"
    );
    let mut loops = BTreeMap::new();
    for (header, body) in &cfg.loops {
        assert!(
            loops.insert(*header, set(body.iter().copied())).is_none(),
            "multiple summaries for header {header}: entry={entry}, graph={graph:?}"
        );
    }
    assert_eq!(
        loops, expected.loops,
        "loops: entry={entry}, graph={graph:?}"
    );
    let depth: BTreeMap<_, _> = (0..n)
        .map(|b| {
            (
                b,
                expected
                    .loops
                    .values()
                    .filter(|body| body.contains(&b))
                    .count(),
            )
        })
        .collect();
    let actual_depth: BTreeMap<_, _> = cfg.loop_depth.iter().map(|(&b, &d)| (b, d)).collect();
    assert_eq!(actual_depth, depth, "depth: entry={entry}, graph={graph:?}");
    for b in 0..n {
        assert_eq!(cfg.is_in_loop(b), depth[&b] > 0);
        assert_eq!(
            cfg.innermost_loop(b),
            innermost(&expected.loops, b),
            "innermost block {b}: entry={entry}, graph={graph:?}"
        );
    }
}

fn permutations(n: usize) -> Vec<Vec<usize>> {
    fn visit(labels: &mut [usize], index: usize, output: &mut Vec<Vec<usize>>) {
        if index == labels.len() {
            output.push(labels.to_vec());
            return;
        }
        for next in index..labels.len() {
            labels.swap(index, next);
            visit(labels, index + 1, output);
            labels.swap(index, next);
        }
    }
    let mut output = Vec::new();
    let mut labels: Vec<_> = (0..n).collect();
    if n <= 5 {
        visit(&mut labels, 0, &mut output);
    } else {
        for shift in 0..n {
            output.push((0..n).map(|b| (b + shift) % n).collect());
            output.push((0..n).map(|b| (n - 1 - b + shift) % n).collect());
        }
        output.push((0..n).step_by(2).chain((1..n).step_by(2)).collect());
        for pair in labels.chunks_exact_mut(2) {
            pair.swap(0, 1);
        }
        output.push(labels);
    }
    output
}

fn check_labels(n: usize, entry: usize, edges: &[(usize, usize)]) {
    let mut graph = vec![Set::new(); n];
    for &(from, to) in edges {
        assert!(from < n && to < n);
        graph[from].insert(to);
    }
    for labels in permutations(n) {
        assert_eq!(set(labels.iter().copied()), set(0..n));
        let mut renamed = vec![Set::new(); n];
        for (from, successors) in graph.iter().enumerate() {
            renamed[labels[from]].extend(successors.iter().map(|&to| labels[to]));
        }
        // Rename edges and entry, then rebuild blocks in ID order: id == position.
        assert_cfg(&renamed, labels[entry]);
    }
}

// Guard every graph family as well as the nonminimum-entry regression: a broken
// intersect must not hang concurrent exhaustive/permutation tests elsewhere.
fn guarded(name: &str, check: impl FnOnce()) {
    const CHILD: &str = "SHAHIN_MIR_CFG_REFERENCE_CHILD";
    if std::env::var(CHILD).ok().as_deref() == Some(name) {
        check();
        return;
    }
    let start = Instant::now();
    let mut child = Command::new(std::env::current_exe().expect("test executable"))
        .args(["--exact", name, "--nocapture", "--test-threads=1"])
        .env(CHILD, name)
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn guarded CFG test");
    let status = loop {
        if let Some(status) = child.try_wait().expect("poll guarded CFG test") {
            break Some(status);
        }
        if start.elapsed() >= Duration::from_secs(5) {
            child.kill().expect("kill timed-out CFG test");
            child.wait().expect("reap timed-out CFG test");
            break None;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(
        status.is_some(),
        "{name} exceeded the five-second CFG timeout"
    );
    assert!(
        status.unwrap().success(),
        "{name} failed in its guarded child process"
    );
}

macro_rules! regression {
    ($name:ident, $n:expr, $entry:expr, $edges:expr) => {
        #[test]
        fn $name() {
            guarded(stringify!($name), || check_labels($n, $entry, $edges));
        }
    };
}

regression!(
    nonmin_entry_diamond,
    4,
    3,
    &[(3, 0), (3, 1), (0, 2), (1, 2)]
);
regression!(
    wrong_idom_non_topological_labels,
    5,
    0,
    &[(0, 3), (3, 1), (3, 2), (1, 4), (2, 4)]
);
regression!(
    branch_loop_reverse_predecessor_closure,
    5,
    0,
    &[(0, 1), (1, 2), (1, 3), (2, 4), (3, 4), (4, 1)]
);
regression!(self_loop_is_a_singleton, 2, 0, &[(0, 1), (1, 1)]);
regression!(entry_backedge_frontier, 3, 0, &[(0, 1), (1, 0), (1, 2)]);
regression!(
    inner_selector_nested_loops,
    5,
    0,
    &[(0, 1), (1, 2), (2, 4), (4, 2), (4, 3), (3, 1)]
);
regression!(
    nested_loop_seven_blocks,
    7,
    0,
    &[
        (0, 1),
        (1, 2),
        (1, 6),
        (2, 3),
        (2, 5),
        (3, 4),
        (4, 3),
        (3, 5),
        (5, 1)
    ]
);
regression!(
    irreducible_cycle_has_no_natural_header,
    4,
    0,
    &[(0, 1), (0, 2), (1, 2), (2, 1), (1, 3), (2, 3)]
);
regression!(
    unreachable_predecessors_do_not_affect_analysis,
    5,
    0,
    &[(0, 1), (1, 2), (2, 1), (3, 2), (3, 0), (4, 3)]
);
regression!(
    same_header_backedges_are_unioned,
    5,
    0,
    &[(0, 1), (1, 2), (1, 3), (1, 4), (2, 1), (3, 1)]
);

#[test]
fn exhaustive_directed_graphs_through_three_blocks() {
    guarded("exhaustive_directed_graphs_through_three_blocks", || {
        let mut cases = 0;
        for n in 1..=3 {
            for mask in 0usize..(1usize << (n * n)) {
                let mut graph = vec![Set::new(); n];
                for (from, successors) in graph.iter_mut().enumerate() {
                    for to in 0..n {
                        if mask & (1usize << (from * n + to)) != 0 {
                            successors.insert(to);
                        }
                    }
                }
                // This enumeration already includes every label permutation.
                for entry in 0..n {
                    assert_cfg(&graph, entry);
                    cases += 1;
                }
            }
        }
        assert_eq!(cases, 1570);
    });
}

#[test]
fn empty_mir_has_no_reachable_blocks_or_dominators() {
    guarded("empty_mir_has_no_reachable_blocks_or_dominators", || {
        assert_cfg(&[], 0)
    });
}

#[test]
fn innermost_requires_a_unique_inclusion_minimal_body() {
    guarded("innermost_requires_a_unique_inclusion_minimal_body", || {
        // Selector-only public summaries intentionally include ambiguity that
        // well-nested natural loops cannot express; these are not CFG fixtures.
        let summaries = [
            (vec![(0, set([0, 1, 2])), (1, set([1, 2, 3, 4]))], None),
            (vec![(0, set([0, 1, 2])), (1, set([0, 1, 2]))], None),
            (
                vec![
                    (0, set([0, 1, 2, 3, 4])),
                    (1, set([1, 2, 3, 4])),
                    (2, set([2])),
                ],
                Some(2),
            ),
        ];
        for (bodies, selected) in summaries {
            let expected: BTreeMap<_, _> = bodies.iter().cloned().collect();
            assert_eq!(innermost(&expected, 2), selected);
            let mut cfg = MirCfg::build(&mir(&vec![Set::new(); 5], 0));
            cfg.loops = bodies
                .into_iter()
                .map(|(h, body)| (h, body.into_iter().collect()))
                .collect();
            cfg.loop_depth = (0..5)
                .map(|b| {
                    (
                        b,
                        expected.values().filter(|body| body.contains(&b)).count(),
                    )
                })
                .collect();
            for _ in 0..2 {
                for b in 0..5 {
                    assert_eq!(cfg.innermost_loop(b), innermost(&expected, b));
                }
                cfg.loops.reverse();
            }
        }
    });
}
