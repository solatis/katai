//! The test of the merge order. It is a property over drawn stacks, which runs hundreds of
//! cases, so it is a unit test of `compute_merge_order`.

use proptest::prelude::*;
use proptest::sample::Index;

use super::*;
use crate::stage_settings::FreeText;
use crate::typed_key::TextSerializable as _;

/// The most work items that a drawn unit has of each kind: merged, in the stack, and
/// without a plan.
const MOST_OF_EACH_KIND: [usize; 3] = [2, 5, 2];

/// A unit without an error: the plans of its open work items form one stack, and each need
/// is merged or lies below its work item.
#[derive(Clone, Debug)]
struct Stack {
    /// All work items, in the order of the events.
    work_items: Vec<WorkItem>,
    merged: BTreeSet<Slug>,
    /// The open work items with a plan, the lowest first. There are at least two, because
    /// `Change::SharedBase` takes two of them.
    open: Vec<Slug>,
    without_plan: BTreeSet<Slug>,
    plan_headers: BTreeMap<Slug, PlanHeader>,
}

impl Stack {
    /// Returns the header of the open work item at `place`, from the lowest.
    fn header_at(&mut self, place: usize) -> &mut PlanHeader {
        let header = self.plan_headers.get_mut(&self.open[place]);
        header.expect("each open work item has a plan")
    }
}

/// A change of one plan that gives an error.
#[derive(Clone, Debug)]
enum Change {
    /// An upper work item gets the base of a lower one.
    SharedBase(Index, Index),
    UnknownBase(Index),
    /// A work item gets the branch of the highest one as its base.
    Cycle(Index),
    /// A work item gets a need that is itself, lies above it or has no plan.
    MisorderedNeed(Index, Index),
    UnknownNeed(Index),
}

fn branch(name: &str) -> BranchName {
    BranchName::parse(name).expect("the test writes names of branches")
}

fn branch_of(slug: &Slug) -> BranchName {
    branch(&format!("branch-of-{slug}"))
}

fn slug(name: &str) -> Slug {
    Slug::try_from(name.to_owned()).expect("the test writes slugs")
}

/// Draws a unit. The names of the work items say nothing about their places in the stack or
/// in the events.
fn drawn_stack() -> impl Strategy<Value = Stack> {
    let [most_merged, most_open, most_without_plan] = MOST_OF_EACH_KIND;
    let most: usize = MOST_OF_EACH_KIND.iter().sum();
    let names: Vec<Slug> = (0..most).map(|i| slug(&format!("item-{i}"))).collect();
    (
        Just(names.clone()).prop_shuffle(),
        Just(names).prop_shuffle(),
        (0..=most_merged, 2..=most_open, 0..=most_without_plan),
        proptest::collection::vec(proptest::collection::vec(any::<bool>(), most), most),
    )
        .prop_map(
            |(names, in_events, (merged, open, without_plan), is_needed)| {
                let planned = merged + open;
                let header = |place: usize| PlanHeader {
                    branch: branch_of(&names[place]),
                    // The lines of a merged one are as old as its merge, and its base can be
                    // gone. The first open one lies on the unit's base.
                    base_branch: match place.checked_sub(merged) {
                        None => branch("gone"),
                        Some(0) => branch("main"),
                        Some(_) => branch_of(&names[place - 1]),
                    },
                    needs: (0..place)
                        .filter(|&lower| is_needed[place][lower])
                        .map(|lower| names[lower].clone())
                        .collect(),
                    pr_title: FreeText::parse("a title").expect("the title is a text"),
                };
                let drawn = &names[..planned + without_plan];
                let work_item = |slug: Slug| WorkItem {
                    slug,
                    ticket: None,
                    status: None,
                };
                Stack {
                    work_items: in_events
                        .into_iter()
                        .filter(|s| drawn.contains(s))
                        .map(work_item)
                        .collect(),
                    merged: names[..merged].iter().cloned().collect(),
                    open: names[merged..planned].to_vec(),
                    without_plan: drawn[planned..].iter().cloned().collect(),
                    plan_headers: (0..planned)
                        .map(|i| (names[i].clone(), header(i)))
                        .collect(),
                }
            },
        )
}

fn drawn_change() -> impl Strategy<Value = Change> {
    let place = any::<Index>;
    prop_oneof![
        (place(), place()).prop_map(|(lower, upper)| Change::SharedBase(lower, upper)),
        place().prop_map(Change::UnknownBase),
        place().prop_map(Change::Cycle),
        (place(), place()).prop_map(|(at, need)| Change::MisorderedNeed(at, need)),
        place().prop_map(Change::UnknownNeed),
    ]
}

/// Makes the change `c` in a plan of `s`. Returns the open work items with a plan in the
/// order that they have then, and the error that the change gives.
fn make_change(s: &mut Stack, c: &Change) -> (Vec<Slug>, MergeOrderError) {
    let open = s.open.clone();
    match c {
        Change::SharedBase(lower, upper) => {
            let lower = lower.index(open.len() - 1);
            let upper = lower + 1 + upper.index(open.len() - 1 - lower);
            let base = s.header_at(lower).base_branch.clone();
            s.header_at(upper).base_branch = base.clone();
            // Two stacks begin at the shared base, and the order takes from both in turn.
            // The one whose first work item comes first by name goes first.
            let mut stacks = [&open[lower..upper], &open[upper..]];
            stacks.sort();
            let work_items = stacks.map(|stack| stack[0].clone()).to_vec();
            let in_turn = (0..open.len())
                .flat_map(|level| stacks.map(|stack| stack.get(level).cloned()))
                .flatten();
            let order = open[..lower].iter().cloned().chain(in_turn).collect();
            (order, MergeOrderError::SharedBase { base, work_items })
        }
        Change::UnknownBase(at) => {
            let at = at.index(open.len());
            let base = branch("unknown");
            s.header_at(at).base_branch = base.clone();
            let work_item = open[at].clone();
            (open, MergeOrderError::UnknownBase { work_item, base })
        }
        Change::Cycle(at) => {
            let at = at.index(open.len());
            s.header_at(at).base_branch = branch_of(open.last().unwrap());
            let mut work_items = open[at..].to_vec();
            work_items.sort();
            let order = [&open[..at], &work_items].concat();
            (order, MergeOrderError::Cycle { work_items })
        }
        Change::MisorderedNeed(at, need) => {
            let at = at.index(open.len());
            let later: Vec<&Slug> = open[at..].iter().chain(&s.without_plan).collect();
            let need = later[need.index(later.len())].clone();
            s.header_at(at).needs.push(need.clone());
            let work_item = open[at].clone();
            (open, MergeOrderError::MisorderedNeed { work_item, need })
        }
        Change::UnknownNeed(at) => {
            let at = at.index(open.len());
            let need = slug("unknown");
            s.header_at(at).needs.push(need.clone());
            let work_item = open[at].clone();
            (open, MergeOrderError::UnknownNeed { work_item, need })
        }
    }
}

proptest! {
    #[test]
    fn a_stack_reads_in_its_order_and_a_wrong_line_gives_its_error(
        mut stack in drawn_stack(),
        change in proptest::option::of(drawn_change()),
    ) {
        let (open, error) = match &change {
            Some(c) => {
                let (open, error) = make_change(&mut stack, c);
                (open, Some(error))
            }
            None => (stack.open.clone(), None),
        };
        let select = |set: &BTreeSet<Slug>| -> Vec<Slug> {
            let slugs = stack.work_items.iter().map(|w| &w.slug);
            slugs.filter(|s| set.contains(s)).cloned().collect()
        };
        let order = [select(&stack.merged), open, select(&stack.without_plan)].concat();

        let found = compute_merge_order(
            &stack.work_items,
            &stack.plan_headers,
            &stack.merged,
            &branch("main"),
        );
        prop_assert_eq!(&found.work_items, &order);

        // A shared base and a cycle also change the order, so a work item can then come before
        // one that it needs.
        let mut expected = Vec::from_iter(error);
        if matches!(change, Some(Change::SharedBase(..) | Change::Cycle(_))) {
            let place = |slug: &Slug| order.iter().position(|s| s == slug);
            for work_item in order.iter().filter(|s| stack.open.contains(s)) {
                let needs = &stack.plan_headers[work_item].needs;
                expected.extend(needs.iter().filter(|need| place(need) > place(work_item)).map(
                    |need| MergeOrderError::MisorderedNeed {
                        work_item: work_item.clone(),
                        need: need.clone(),
                    },
                ));
            }
        }
        prop_assert_eq!(found.errors, expected);
    }
}
