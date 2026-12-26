// Exact best-first search over one item per part plus fillers (decorations, added
// skills and set bonuses) that raise skills and use up slots or other resources.
//
// Two upper bounds steer it, and neither can be too low:
// - Prices: for any prices >= 0 on the ">=" rows,
//     score(x) <= sum over parts of max(score + prices * row) - prices * need.
//   The LP only suggests good prices. They are rounded to integers before use, so
//   floating point error can cost speed but never a wrong or missing answer.
// - Filling: the picked items plus the best of every column over the open parts,
//   completed with the cheapest fillers. With no open part this is the real score.
//
// Only items that no other one beats in every row take part at first. Putting a beaten
// item in the place of its better never makes a set better, so such a set is looked at
// only after the set it came from was found.
use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;

pub(crate) const PARTS: usize = 6;
const PRICE_UNIT: i64 = 64;
// Steps a tree may take without an answer before it is split. Setting up the two
// halves costs about as much.
const PATIENCE: usize = if cfg!(test) { 9 } else { 1600 };
// Stands for leaving a part empty in an item list.
const NOTHING: u32 = u32::MAX;
const MEMO_LIMIT: usize = 200_000;
// How far back to look for a close better item.
const NEAR: usize = 16;

pub(crate) struct Item {
    pub id: usize,
    pub score: i64,
    // Contribution to each row of `Model::need`, then the supply of each resource.
    pub row: Vec<i32>,
}

// The items of one part, best score first.
pub(crate) struct Part {
    items: Vec<Item>,
    // The items nothing beats.
    front: Vec<u32>,
    // By item, the ones to look at once it was used. Every beaten item is in one list.
    next: Vec<Vec<u32>>,
}

impl Part {
    pub fn new(mut items: Vec<Item>) -> Part {
        items.sort_by_key(|item| Reverse((item.score, item.row.iter().sum::<i32>())));
        let mut front: Vec<u32> = Vec::new();
        let mut next = vec![Vec::new(); items.len()];
        for (index, item) in items.iter().enumerate() {
            let beats = |other: u32| {
                let row = &items[other as usize].row;
                row.iter().zip(&item.row).all(|(a, b)| a >= b)
            };
            let Some(better) = front.iter().copied().find(|other| beats(*other)) else {
                front.push(index as u32);
                continue;
            };
            // A closer one keeps the lists short.
            let close = (index.saturating_sub(NEAR) as u32..index as u32).rev();
            let close = close.into_iter().find(|other| beats(*other));
            next[close.unwrap_or(better) as usize].push(index as u32);
        }
        Part { items, front, next }
    }

    fn get(&self, item: u32) -> Option<&Item> {
        (item != NOTHING).then(|| &self.items[item as usize])
    }

    fn price(&self, item: u32, caps: &[i32], prices: &[i64]) -> i64 {
        let Some(item) = self.get(item) else {
            // Capped columns can be negative for every item, so nothing counts too.
            let row = caps.iter().zip(prices);
            return row.map(|(cap, price)| (*cap).min(0) as i64 * price).sum();
        };
        let row = item.row.iter().zip(caps).zip(prices);
        let row = row.map(|((value, cap), price)| *value.min(cap) as i64 * price);
        item.score * PRICE_UNIT + row.sum::<i64>()
    }

    fn column(&self, item: u32, column: usize) -> i64 {
        self.get(item).map_or(0, |item| match column {
            0 => item.score,
            _ => item.row[column - 1] as i64,
        })
    }

    // Ids of the items nothing beats.
    pub fn front(&self) -> impl Iterator<Item = usize> + '_ {
        self.front.iter().map(|item| self.items[*item as usize].id)
    }
}

#[derive(Clone)]
pub(crate) struct Filler {
    pub id: usize,
    // More than this many never help.
    pub count: i32,
    pub cost: i64,
    // Contribution to the first `Model::filled` rows.
    pub row: Vec<i32>,
    // How much of each resource it uses.
    pub takes: Vec<i32>,
    // Whether the check has a say in it.
    pub checked: bool,
}

#[derive(Clone)]
pub(crate) struct Model {
    pub parts: [Arc<Part>; PARTS],
    // Parts that may not stay empty.
    pub forced: [bool; PARTS],
    pub fillers: Vec<Filler>,
    // Copies of fillers that a full set has to use when it can. Leaving that open until
    // then only makes the bounds looser.
    pub imposed: Vec<Filler>,
    // Lower bound of each row: `skills` rows fillers raise, then rows they lower (up
    // to `filled`), then rows they do not touch.
    pub need: Vec<i32>,
    pub skills: usize,
    pub filled: usize,
    // Supply of each resource that no item brings.
    pub spare: Vec<i32>,
    // From this resource on, any supply counts as one.
    pub single: usize,
}

impl Model {
    fn width(&self) -> usize {
        self.need.len() + self.spare.len()
    }
}

pub(crate) struct Answer {
    // Part and item id.
    pub items: Vec<(usize, usize)>,
    // Filler id and count.
    pub fillers: Vec<(usize, i32)>,
}

// Rejects fillings that the rows allow but the game does not. Adding a filler to a
// rejected one never helps.
pub(crate) type Check = Box<dyn Fn(&[(usize, usize)], &[(usize, i32)]) -> bool + Send>;

// Item indexes, or NOTHING, that a tree may use for one part.
type List = Arc<Vec<u32>>;

// One region of the search with its own prices.
struct Tree {
    model: usize,
    lists: [List; PARTS],
    caps: Caps,
    prices: Vec<i64>,
    bound: i64,
    // How much of each item the LP solution uses.
    shares: Vec<(usize, u32, f64)>,
    // Set up when the tree is first reached.
    open: Option<Open>,
    steps: usize,
    // Split when this many steps bring no answer.
    patience: usize,
}

// What a value in each row may count for at most, per part and for fillers. When a
// part gives at least `least` and the parts together lack `missing`, more than
// `least + missing` never helps. Capping there keeps every answer valid and stops
// the LP from meeting a need with a small fraction of a strong item.
struct Caps {
    parts: [Vec<i32>; PARTS],
    fillers: Vec<i32>,
}

impl Caps {
    fn new(model: &Model, lists: &[List; PARTS]) -> Caps {
        let width = model.width();
        let mut parts = [const { Vec::new() }; PARTS];
        for ((caps, part), list) in parts.iter_mut().zip(&model.parts).zip(lists) {
            *caps = vec![i32::MAX; width];
            for item in list.iter() {
                match part.get(*item) {
                    Some(item) => {
                        for (cap, value) in caps.iter_mut().zip(&item.row) {
                            *cap = (*cap).min(*value);
                        }
                    }
                    None => caps.iter_mut().for_each(|cap| *cap = (*cap).min(0)),
                }
            }
        }
        let mut fillers = vec![i32::MAX; width];
        for (row, need) in model.need.iter().enumerate() {
            let least: i32 = parts.iter().map(|caps| caps[row]).sum();
            fillers[row] = (need - least).max(0);
        }
        // Fillers lower the upper limit rows, which breaks the argument there.
        fillers[model.skills..model.filled].fill(i32::MAX);
        for caps in &mut parts {
            for (cap, missing) in caps.iter_mut().zip(&fillers) {
                *cap = if *missing == i32::MAX {
                    i32::MAX
                } else {
                    *cap + missing
                };
            }
        }
        Caps { parts, fillers }
    }
}

struct Open {
    // Price and item, best price first.
    choices: [Vec<(i64, u32)>; PARTS],
    order: [usize; PARTS],
    // Per depth: best score and best columns, minus the need, of the open parts.
    rest: Vec<(i64, Vec<i32>)>,
}

#[derive(Clone, Copy)]
struct Node {
    price_bound: i64,
    fill_bound: i64,
    // Go deep before wide: set when any answer will do.
    dive: bool,
    // Number of decided parts; the last of them still has untried siblings.
    depth: u8,
    tree: u32,
    picks: [u16; PARTS],
}

impl Node {
    fn bound(&self) -> i64 {
        self.price_bound.min(self.fill_bound)
    }

    // Deeper first among equals, and first of all when diving.
    fn key(&self) -> (i64, u8, Reverse<u32>, Reverse<[u16; PARTS]>) {
        let dive = if self.dive {
            (self.depth as i64) << 56
        } else {
            0
        };
        (
            dive + self.bound(),
            self.depth,
            Reverse(self.tree),
            Reverse(self.picks),
        )
    }
}

impl PartialEq for Node {
    fn eq(&self, other: &Node) -> bool {
        self.key() == other.key()
    }
}

impl Eq for Node {}

impl PartialOrd for Node {
    fn partial_cmp(&self, other: &Node) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Node {
    #[inline]
    fn cmp(&self, other: &Node) -> Ordering {
        self.key().cmp(&other.key())
    }
}

// A set with its exact score.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Found {
    score: i64,
    model: Reverse<usize>,
    // Item by part, or NOTHING.
    items: Reverse<[u32; PARTS]>,
    fillers: Box<[u16]>,
}

pub(crate) struct Solver {
    // The answers are those of any of these. They share their item ids.
    models: Vec<Model>,
    memos: Vec<Memo>,
    // Any answer will do.
    any: bool,
    check: Option<Check>,
    // None once split; nodes left over from it are dropped when they come up.
    trees: Vec<Option<Tree>>,
    heap: BinaryHeap<Node>,
    floors: Vec<i64>,
    found: BinaryHeap<Found>,
    // What was in `found` before. Sets come again after splits and from several betters.
    seen: HashSet<(usize, [u32; PARTS])>,
    // Answers with an empty part: anything containing one is skipped.
    partial: Vec<Vec<(usize, usize)>>,
    // The other answers. They come again from other models.
    full: HashSet<Vec<(usize, usize)>>,
    // Working space.
    left: Vec<i32>,
    base: Vec<i32>,
}

impl Solver {
    pub fn new(mut models: Vec<Model>, any: bool, check: Option<Check>) -> Solver {
        for model in &mut models {
            drop_useless(&mut model.fillers);
        }
        let mut solver = Solver {
            memos: models.iter().map(Memo::new).collect(),
            floors: models.iter().map(|m| floor(m) * PRICE_UNIT).collect(),
            any,
            check,
            trees: Vec::new(),
            heap: BinaryHeap::new(),
            found: BinaryHeap::new(),
            seen: HashSet::new(),
            partial: Vec::new(),
            full: HashSet::new(),
            left: Vec::new(),
            base: Vec::new(),
            models,
        };
        for model in 0..solver.models.len() {
            solver.plant(model);
        }
        solver
    }

    fn plant(&mut self, index: usize) {
        let model = &self.models[index];
        let (parts, need) = (model.parts.clone(), model.need.len());
        let empty = model.need.iter().map(|need| -need);
        let empty: Vec<i32> = empty.chain(model.spare.iter().copied()).collect();
        let forced = model.forced;
        let lists: [List; PARTS] = std::array::from_fn(|part| {
            let items = &parts[part].items;
            let used = |item: &u32| forced[part] || !is_idle(&items[*item as usize], need);
            let front = parts[part].front.iter().copied().filter(used);
            let nothing = (!forced[part]).then_some(NOTHING);
            Arc::new(nothing.into_iter().chain(front).collect())
        });
        self.grow(index, lists, i64::MAX);
        if forced.contains(&true) {
            return;
        }
        // Idle items are answers only alone, when the fillers can do everything.
        self.left = empty.clone();
        if self.settle(index, true).is_none() {
            return;
        }
        for (part, list) in parts.iter().enumerate() {
            let items = list.items.iter().enumerate();
            for (place, item) in items.filter(|(_, item)| is_idle(item, need)) {
                self.left.clear();
                let row = empty.iter().zip(&item.row);
                self.left.extend(row.map(|(a, b)| a + b));
                if self.settle(index, true).is_some() {
                    let mut items = [NOTHING; PARTS];
                    items[part] = place as u32;
                    self.find(index, items, item.score);
                    if self.any && !self.found.is_empty() {
                        return;
                    }
                }
            }
        }
    }

    // The next best answer, or None when nothing is left. `stop` is polled so a
    // long search can be interrupted without losing its place.
    pub fn next(&mut self, stop: impl Fn() -> bool) -> Option<Answer> {
        loop {
            if stop() {
                return None;
            }
            let bound = self.heap.peek().map(|node| node.bound());
            if let Some(found) = self.found.peek() {
                // Any answer will do, or nothing open can beat this one.
                if self.any || bound.is_none_or(|bound| found.score * PRICE_UNIT >= bound) {
                    let found = self.found.pop().unwrap();
                    if let Some(answer) = self.answer(found) {
                        return Some(answer);
                    }
                    continue;
                }
            }
            let Some(mut node) = self.heap.pop() else {
                break;
            };
            let id = node.tree as usize;
            if node.depth == 0 {
                self.open(id);
                node.depth = 1;
            }
            let Some(tree) = &mut self.trees[id] else {
                continue;
            };
            tree.steps += 1;
            if tree.steps >= tree.patience {
                // Only once: a tree that cannot be split goes on as it is.
                tree.patience = usize::MAX;
                if self.split(id) {
                    continue;
                }
            }
            self.expand(node);
        }
        None
    }

    pub fn is_done(&self) -> bool {
        self.heap.is_empty() && self.found.is_empty()
    }

    fn model_of(&self, node: &Node) -> usize {
        self.trees[node.tree as usize].as_ref().unwrap().model
    }

    // Adds the tree of these item lists unless it has no answer. `limit` is the
    // bound of the tree it was split from.
    fn grow(&mut self, index: usize, lists: [List; PARTS], limit: i64) {
        if lists.iter().any(|list| list.is_empty()) {
            return;
        }
        let model = &self.models[index];
        let caps = Caps::new(model, &lists);
        let (prices, shares) = lp_prices(model, &lists, &caps);
        let mut bound = model.fillers.iter().fold(0, |sum, filler| {
            sum + filler.count as i64 * gain(filler, &caps.fillers, model, &prices).max(0)
        });
        let spare = model.spare.iter().map(|spare| -spare);
        for (need, price) in model.need.iter().copied().chain(spare).zip(&prices) {
            bound -= need as i64 * price;
        }
        for ((part, list), caps) in model.parts.iter().zip(&lists).zip(&caps.parts) {
            let best = list.iter().map(|item| part.price(*item, caps, &prices));
            bound += best.max().unwrap();
        }
        let node = Node {
            price_bound: bound,
            fill_bound: limit,
            dive: self.any,
            depth: 0,
            tree: self.trees.len() as u32,
            picks: [0; PARTS],
        };
        let bound = node.bound();
        if bound < self.floors[index] {
            return;
        }
        self.trees.push(Some(Tree {
            model: index,
            lists,
            caps,
            prices,
            bound,
            shares,
            open: None,
            steps: 0,
            patience: PATIENCE,
        }));
        self.heap.push(node);
    }

    fn open(&mut self, tree: usize) {
        let Some(tree) = self.trees[tree].as_mut() else {
            return;
        };
        let model = &self.models[tree.model];
        let choices: [Vec<(i64, u32)>; PARTS] = std::array::from_fn(|part| {
            let items = tree.lists[part].iter();
            let caps = &tree.caps.parts[part];
            let price = |item: &u32| (model.parts[part].price(*item, caps, &tree.prices), *item);
            let mut choices: Vec<_> = items.map(price).collect();
            // Stable, so an empty part comes before items that add nothing.
            choices.sort_by_key(|(price, _)| Reverse(*price));
            choices
        });
        // Parts with few good choices first keep the tree narrow.
        let mut order = std::array::from_fn(|part| part);
        order.sort_by_key(|part: &usize| {
            let list = &choices[*part];
            list.partition_point(|(price, _)| *price > list[0].0 - 800_000 * PRICE_UNIT)
        });

        let need = model.need.iter().map(|need| -need);
        let row: Vec<i32> = need.chain(model.spare.iter().copied()).collect();
        let mut rest = vec![(0, row)];
        for part in order.iter().rev() {
            let (mut score, mut row) = rest[rest.len() - 1].clone();
            let mut best = vec![i32::MIN; row.len()];
            let mut best_score = i64::MIN;
            for item in tree.lists[*part].iter() {
                match model.parts[*part].get(*item) {
                    Some(item) => {
                        best_score = best_score.max(item.score);
                        for (best, value) in best.iter_mut().zip(&item.row) {
                            *best = (*best).max(*value);
                        }
                    }
                    None => {
                        best_score = best_score.max(0);
                        best.iter_mut().for_each(|best| *best = (*best).max(0));
                    }
                }
            }
            score += best_score;
            for (slot, best) in row.iter_mut().zip(best) {
                *slot += best;
            }
            rest.push((score, row));
        }
        rest.reverse();
        tree.open = Some(Open {
            choices,
            order,
            rest,
        });
    }

    // Replaces a tree by two that divide one part between them. Each gets prices
    // of its own, which bound it more tightly. False when nothing is left to
    // divide.
    fn split(&mut self, tree: usize) -> bool {
        let old = self.trees[tree].as_ref().unwrap();
        let Some((part, column, limit)) = self.division(old) else {
            return false;
        };
        let old = self.trees[tree].take().unwrap();
        let (lists, bound) = (old.lists, old.bound);
        let items = &self.models[old.model].parts[part];
        let (high, low): (Vec<u32>, Vec<u32>) = lists[part]
            .iter()
            .partition(|item| items.column(**item, column) >= limit);
        for list in [high, low] {
            let mut lists = lists.clone();
            lists[part] = Arc::new(list);
            self.grow(old.model, lists, bound);
        }
        true
    }

    // The part, column and value that cut the LP solution most evenly, so that
    // neither half can keep it. Column 0 is the score.
    fn division(&self, tree: &Tree) -> Option<(usize, usize, i64)> {
        let model = &self.models[tree.model];
        let columns = 1 + model.width();
        let mut best = (0.01, None);
        for (index, part) in model.parts.iter().enumerate() {
            let shares = tree.shares.iter().filter(|(part, ..)| *part == index);
            let mut shares: Vec<(u32, f64)> = shares.map(|(_, item, x)| (*item, *x)).collect();
            if tree.lists[index].contains(&NOTHING) {
                let used: f64 = shares.iter().map(|(_, share)| share).sum();
                shares.push((NOTHING, 1.0 - used));
            }
            for column in 0..columns {
                for (item, _) in &shares {
                    let limit = part.column(*item, column);
                    let (mut high, mut low) = (0.0, 0.0);
                    for (item, share) in &shares {
                        if part.column(*item, column) >= limit {
                            high += share;
                        } else {
                            low += share;
                        }
                    }
                    if high.min(low) > best.0 {
                        best = (high.min(low), Some((index, column, limit)));
                    }
                }
            }
        }
        // The LP already picks whole items: divide any column that still differs.
        best.1.or_else(|| {
            (0..PARTS)
                .flat_map(|part| (1..columns).chain([0]).map(move |column| (part, column)))
                .find_map(|(part, column)| {
                    let list = tree.lists[part].iter();
                    let values = list.map(|item| model.parts[part].column(*item, column));
                    let (low, high) = values.fold((i64::MAX, i64::MIN), |(low, high), value| {
                        (low.min(value), high.max(value))
                    });
                    (low < high).then_some((part, column, high))
                })
        })
    }

    fn opened(&self, node: &Node) -> &Open {
        let tree = self.trees[node.tree as usize].as_ref().unwrap();
        tree.open.as_ref().unwrap()
    }

    fn picked<'a>(&'a self, node: &'a Node) -> impl Iterator<Item = (usize, &'a Item)> {
        let model = &self.models[self.model_of(node)];
        let open = self.opened(node);
        let parts = open.order[..node.depth as usize].iter();
        parts.zip(&node.picks).filter_map(move |(part, pick)| {
            let (_, item) = open.choices[*part][*pick as usize];
            Some((*part, model.parts[*part].get(item)?))
        })
    }

    // Decides the part of the deepest pick. Siblings follow right here for as long as
    // they would come off the heap next anyway.
    fn expand(&mut self, mut node: Node) {
        let depth = node.depth as usize;
        let id = node.tree as usize;
        let index = self.model_of(&node);
        let floor = self.floors[index];
        let mut base = std::mem::take(&mut self.base);
        node.depth -= 1;
        let base_score = self.sum(&node, depth, &mut base);
        node.depth += 1;
        loop {
            let model = &self.models[index];
            let open = self.trees[id].as_ref().unwrap().open.as_ref().unwrap();
            let part = open.order[depth - 1];
            let list = &open.choices[part];
            let pick = node.picks[depth - 1] as usize;
            let item = model.parts[part].get(list[pick].1);
            let next = list.get(pick + 1).map(|next| next.0 - list[pick].0);
            let stats = model.filled..model.need.len();
            let fits = match item {
                Some(item) => stats.into_iter().all(|row| base[row] + item.row[row] >= 0),
                None => stats.into_iter().all(|row| base[row] >= 0),
            };
            if fits {
                self.left.clone_from(&base);
                let mut score = base_score;
                if let Some(item) = item {
                    score += item.score;
                    for (slot, value) in self.left.iter_mut().zip(&item.row) {
                        *slot += value;
                    }
                }
                match self.settle(index, depth == PARTS) {
                    Some(cost) if depth < PARTS => {
                        let mut child = node;
                        child.depth += 1;
                        child.fill_bound = (score - cost) * PRICE_UNIT;
                        if child.bound() >= floor {
                            self.heap.push(child);
                        }
                    }
                    Some(_) => {
                        let open = self.opened(&node);
                        let mut items = [NOTHING; PARTS];
                        let picks = open.order.iter().zip(&node.picks);
                        for (part, pick) in picks {
                            items[*part] = open.choices[*part][*pick as usize].1;
                        }
                        self.find(index, items, score);
                    }
                    None => {}
                }
            }
            let Some(step) = next else {
                break;
            };
            node.price_bound += step;
            node.picks[depth - 1] += 1;
            if node.bound() < floor {
                break;
            }
            if self.heap.peek().is_some_and(|top| *top > node) {
                self.heap.push(node);
                break;
            }
            self.trees[id].as_mut().unwrap().steps += 1;
        }
        self.base = base;
    }

    // Adds the picks of a node to the best of the parts from `open` on.
    fn sum(&self, node: &Node, open: usize, row: &mut Vec<i32>) -> i64 {
        let (score, rest) = &self.opened(node).rest[open];
        let mut score = *score;
        row.clone_from(rest);
        for (_, item) in self.picked(node) {
            score += item.score;
            for (slot, value) in row.iter_mut().zip(&item.row) {
                *slot += value;
            }
        }
        score
    }

    // Turns the sums in `left` into what the fillers have to fill, and returns the
    // least they cost. None when some row cannot be met. `full` tells that every part
    // is decided.
    fn settle(&mut self, index: usize, full: bool) -> Option<i64> {
        let model = &self.models[index];
        let stats = model.filled..model.need.len();
        if self.left[stats.clone()].iter().any(|value| *value < 0) {
            return None;
        }
        self.left.drain(stats);
        for value in &mut self.left[model.filled + model.single..] {
            *value = (*value).min(1);
        }
        for filler in model.imposed.iter().filter(|_| full) {
            let supply = self.left[model.filled..].iter().zip(&filler.takes);
            if supply.into_iter().all(|(left, takes)| left >= takes) {
                place(filler, &mut self.left, 1);
            }
        }
        self.memos[index].cost(model, &mut self.left)
    }

    // Keeps a set whose sums `settle` just accepted. `score` is that of its items.
    fn find(&mut self, index: usize, items: [u32; PARTS], score: i64) {
        if !self.seen.insert((index, items)) {
            return;
        }
        let model = &self.models[index];
        let Some(cheapest) = self.memos[index].filling(&self.left) else {
            return;
        };
        let (mut cost, mut fillers) = (cheapest.cost, cheapest.fillers.clone());
        if let Some(check) = &self.check {
            let ids = ids_of(model, &items);
            let accept = |fillers: &[u16]| check(&ids, &counted(model, fillers));
            if !accept(&fillers) {
                match cheapest_filling(model, &self.memos[index].least, &mut self.left, &accept) {
                    Some(filling) => (cost, fillers) = (filling.cost, filling.fillers),
                    None => return,
                }
            }
        }
        self.found.push(Found {
            score: score - cost,
            model: Reverse(index),
            items: Reverse(items),
            fillers,
        });
    }

    // Looks at the sets with one item replaced by one that it beats.
    fn find_next(&mut self, index: usize, items: &[u32; PARTS]) {
        let model = &self.models[index];
        let (parts, forced, need) = (model.parts.clone(), model.forced, model.need.len());
        let mut sums: Vec<i32> = model.need.iter().map(|need| -need).collect();
        sums.extend(&model.spare);
        let mut score = 0;
        for (part, item) in parts.iter().zip(items) {
            if let Some(item) = part.get(*item) {
                score += item.score;
                for (sum, value) in sums.iter_mut().zip(&item.row) {
                    *sum += value;
                }
            }
        }
        for (place, part) in parts.iter().enumerate() {
            let Some(old) = part.get(items[place]) else {
                continue;
            };
            for next in &part.next[items[place] as usize] {
                let new = &part.items[*next as usize];
                if !forced[place] && is_idle(new, need) {
                    continue;
                }
                self.left.clear();
                let values = sums.iter().zip(&old.row).zip(&new.row);
                self.left
                    .extend(values.map(|((sum, old), new)| sum - old + new));
                if self.settle(index, true).is_some() {
                    let mut items = *items;
                    items[place] = *next;
                    self.find(index, items, score - old.score + new.score);
                }
            }
        }
    }

    fn answer(&mut self, found: Found) -> Option<Answer> {
        let (Reverse(index), Reverse(items)) = (found.model, found.items);
        if !self.any {
            self.find_next(index, &items);
        }
        let model = &self.models[index];
        let items = ids_of(model, &items);
        if items.is_empty() || self.full.contains(&items) {
            return None;
        }
        let mut partial = self.partial.iter();
        if partial.any(|known| known.iter().all(|item| items.contains(item))) {
            return None;
        }
        let fillers = counted(model, &found.fillers);
        if items.len() < PARTS {
            self.partial.push(items.clone());
        } else {
            self.full.insert(items.clone());
        }
        Some(Answer { items, fillers })
    }
}

// Part and item id of every item of a set.
fn ids_of(model: &Model, items: &[u32; PARTS]) -> Vec<(usize, usize)> {
    let parts = model.parts.iter().zip(items).enumerate();
    parts
        .filter_map(|(part, (list, item))| Some((part, list.get(*item)?.id)))
        .collect()
}

// Filler ids with how often each is used.
fn counted(model: &Model, fillers: &[u16]) -> Vec<(usize, i32)> {
    let mut counts: Vec<(usize, i32)> = Vec::new();
    for filler in fillers {
        let id = model.fillers[*filler as usize].id;
        match counts.iter_mut().find(|(known, _)| *known == id) {
            Some((_, count)) => *count += 1,
            None => counts.push((id, 1)),
        }
    }
    counts
}

// Leaving the part empty is as good, so a set with an idle item always contains
// an answer without it, unless it is the only item and nothing at all is needed.
fn is_idle(item: &Item, need: usize) -> bool {
    item.score <= 0
        && item.row[..need].iter().all(|value| *value <= 0)
        && item.row[need..].iter().all(|value| *value == 0)
}

// Drops fillers that raise nothing, and those another one can always stand in for.
fn drop_useless(fillers: &mut Vec<Filler>) {
    fillers.retain(|f| f.count > 0 && f.row.iter().any(|value| *value > 0));
    let stands_in = |a: &Filler, b: &Filler| {
        a.cost <= b.cost
            && a.row.iter().zip(&b.row).all(|(a, b)| a >= b)
            && a.takes.iter().zip(&b.takes).all(|(a, b)| a <= b)
    };
    let all = fillers.clone();
    let mut index = 0;
    fillers.retain(|filler| {
        index += 1;
        !all.iter().enumerate().any(|(other, f)| {
            // Of two that stand in for each other, the first stays.
            other != index - 1
                && stands_in(f, filler)
                && (other < index - 1 || !stands_in(filler, f))
        })
    });
}

// No answer scores lower than this.
fn floor(model: &Model) -> i64 {
    let need = model.need.len();
    let scores = model.parts.iter().map(|part| {
        let scores = part.items.iter().map(|item| item.score);
        scores.min().unwrap_or(0).min(0)
    });
    // Each filler uses some resource, so the supply limits how many there can be.
    let most = |resource: usize| -> i64 {
        let supply = model.parts.iter().map(|part| {
            let supply = part.items.iter().map(|item| item.row[need + resource]);
            supply.max().unwrap_or(0).max(0) as i64
        });
        supply.sum::<i64>() + model.spare[resource].max(0) as i64
    };
    let costs = (0..model.spare.len()).map(|resource| {
        let users = model.fillers.iter().filter(|f| f.takes[resource] > 0);
        users.map(|f| f.cost).max().unwrap_or(0) * most(resource)
    });
    scores.sum::<i64>() - costs.sum::<i64>()
}

// Remembers the cheapest filling for each amount left to fill.
struct Memo {
    known: HashMap<Box<[i32]>, Option<Filling>, BuildHasherDefault<WordHasher>>,
    least: Least,
    // The ways to raise a skill by some levels that no other way beats.
    ways: HashMap<(usize, i32), Arc<Vec<Way>>>,
}

struct Filling {
    cost: i64,
    fillers: Box<[u16]>,
}

struct Way {
    cost: i64,
    fillers: Vec<u16>,
    // What it adds to the filled rows, then to the resources.
    change: Vec<i32>,
}

impl Memo {
    fn new(model: &Model) -> Memo {
        Memo {
            known: HashMap::default(),
            least: Least::new(model),
            ways: HashMap::new(),
        }
    }

    // `left` holds supply minus need for the filled rows, then the free resources.
    // Surplus skill levels are cut off first, so equal cases share an entry.
    fn cost(&mut self, model: &Model, left: &mut [i32]) -> Option<i64> {
        for value in &mut left[..model.skills] {
            *value = (*value).min(0);
        }
        if let Some(filling) = self.known.get(&*left) {
            return filling.as_ref().map(|filling| filling.cost);
        }
        let filling = self.fill(model, left);
        let cost = filling.as_ref().map(|filling| filling.cost);
        if self.known.len() >= MEMO_LIMIT {
            self.known.clear();
        }
        self.known.insert((&*left).into(), filling);
        cost
    }

    // Fills the first unmet skill in every way worth trying, and the rest by itself.
    fn fill(&mut self, model: &Model, left: &[i32]) -> Option<Filling> {
        if left[model.skills..].iter().any(|value| *value < 0) {
            return None;
        }
        let Some(skill) = left[..model.skills].iter().position(|value| *value < 0) else {
            return Some(Filling {
                cost: 0,
                fillers: Box::new([]),
            });
        };
        let mut sums = Vec::new();
        self.least.cost(left, model.filled, &mut sums)?;
        let ways = self.ways(model, skill, -left[skill]);
        let mut tries: Vec<(i64, &Way, Vec<i32>)> = Vec::new();
        for way in ways.iter() {
            let change = left.iter().zip(&way.change);
            let mut left: Vec<i32> = change.map(|(left, change)| left + change).collect();
            if left[model.skills..].iter().any(|value| *value < 0) {
                continue;
            }
            for value in &mut left[..model.skills] {
                *value = (*value).min(0);
            }
            if let Some(least) = self.least.cost(&left, model.filled, &mut sums) {
                tries.push((way.cost + least, way, left));
            }
        }
        tries.sort_by_key(|(least, ..)| *least);
        let mut best: Option<Filling> = None;
        for (least, way, mut left) in tries {
            if best.as_ref().is_some_and(|best| least >= best.cost) {
                break;
            }
            let Some(rest) = self.cost(model, &mut left) else {
                continue;
            };
            let cost = way.cost + rest;
            if best.as_ref().is_none_or(|best| cost < best.cost) {
                let mut fillers = way.fillers.clone();
                fillers.extend(self.filling(&left).into_iter().flat_map(|f| &f.fillers));
                best = Some(Filling {
                    cost,
                    fillers: fillers.into(),
                });
            }
        }
        best
    }

    fn filling(&self, left: &[i32]) -> Option<&Filling> {
        self.known.get(left)?.as_ref()
    }

    fn ways(&mut self, model: &Model, skill: usize, levels: i32) -> Arc<Vec<Way>> {
        let ways = self.ways.entry((skill, levels));
        let new = || {
            let mut all = Vec::new();
            let width = model.filled + model.spare.len();
            let none = Way {
                cost: 0,
                fillers: Vec::new(),
                change: vec![0; width],
            };
            add_ways(model, skill, levels, none, &mut all);
            all.sort_by_key(|way| way.cost);
            let mut kept: Vec<Way> = Vec::new();
            for way in all {
                let beats = |other: &Way| {
                    let mut change = other.change.iter().zip(&way.change).enumerate();
                    change.all(|(row, (a, b))| row == skill || a >= b)
                };
                if !kept.iter().any(beats) {
                    kept.push(way);
                }
            }
            Arc::new(kept)
        };
        ways.or_insert_with(new).clone()
    }
}

// Every combination, in ascending order of fillers, without a spare one.
fn add_ways(model: &Model, skill: usize, levels: i32, way: Way, all: &mut Vec<Way>) {
    if way.change[skill] >= levels {
        all.push(way);
        return;
    }
    let start = way.fillers.last().map_or(0, |last| *last as usize);
    for (index, filler) in model.fillers.iter().enumerate().skip(start) {
        let used = way.fillers.iter().filter(|f| **f as usize == index).count() as i32;
        if filler.row[skill] <= 0 || used >= filler.count {
            continue;
        }
        let mut change = way.change.clone();
        place(filler, &mut change, 1);
        let mut fillers = way.fillers.clone();
        fillers.push(index as u16);
        let cost = way.cost + filler.cost;
        let way = Way {
            cost,
            fillers,
            change,
        };
        add_ways(model, skill, levels, way, all);
    }
}

// The cheapest filling the check accepts.
fn cheapest_filling(
    model: &Model,
    least: &Least,
    left: &mut [i32],
    accept: &dyn Fn(&[u16]) -> bool,
) -> Option<Filling> {
    // Items alone can break an upper limit.
    if left[model.skills..].iter().any(|value| *value < 0) {
        return None;
    }
    let mut fill = Fill {
        model,
        least,
        sums: Vec::new(),
        accept,
        best: None,
        stack: Vec::new(),
        counts: vec![0; model.fillers.len()],
    };
    fill.run(left, 0, (0, 0));
    fill.best
}

// The least that raising each skill by some levels takes, whatever the other skills
// need: the cost, then each resource, then all resources together.
struct Least {
    // By skill, then by level, then one value for each of those.
    skills: Vec<Vec<Vec<i64>>>,
    // Resources whose supply adds up. The others are left out of the last value.
    single: usize,
}

const NEVER: i64 = 1 << 40;

impl Least {
    fn new(model: &Model) -> Least {
        let most = |row: usize| {
            // Items may lower a skill, so more than the need can be missing.
            let lowest = model.parts.iter().map(|part| {
                let values = part.items.iter().map(|item| item.row[row]);
                values.min().unwrap_or(0).min(0)
            });
            (model.need[row] - lowest.sum::<i32>()).max(0) as usize
        };
        let width = model.spare.len() + 2;
        let skills = (0..model.skills).map(|row| {
            // A filler for several skills counts for each with its share only.
            let useful = model.fillers.iter().filter(|filler| filler.row[row] > 0);
            let useful: Vec<(usize, Vec<i64>)> = useful
                .map(|filler| {
                    let raised = filler.row[..model.skills].iter().filter(|v| **v > 0);
                    let raised = raised.count() as i64;
                    let mut uses = vec![filler.cost / raised];
                    // Resources are whole numbers, so shares of them are rounded down.
                    uses.extend(filler.takes.iter().map(|take| *take as i64 / raised));
                    let all = filler.takes[..model.single].iter();
                    uses.push(all.map(|take| *take as i64).sum::<i64>() / raised);
                    (filler.row[row] as usize, uses)
                })
                .collect();
            let mut levels = vec![vec![0; width]];
            for level in 1..=most(row) {
                let mut least = vec![NEVER; width];
                for (raise, uses) in &useful {
                    let before = &levels[level.saturating_sub(*raise)];
                    for ((least, before), uses) in least.iter_mut().zip(before).zip(uses) {
                        *least = (*least).min(before + uses);
                    }
                }
                levels.push(least);
            }
            levels
        });
        Least {
            skills: skills.collect(),
            single: model.single,
        }
    }

    // The least cost to fill what is left, or None when the resources cannot do it.
    fn cost(&self, left: &[i32], filled: usize, sums: &mut Vec<i64>) -> Option<i64> {
        let resources = &left[filled..];
        sums.clear();
        sums.resize(resources.len() + 2, 0);
        for (levels, left) in self.skills.iter().zip(left).filter(|(_, left)| **left < 0) {
            let least = levels.get(-*left as usize)?;
            for (sum, least) in sums.iter_mut().zip(least) {
                *sum += least;
            }
        }
        let all: i64 = resources[..self.single].iter().map(|v| *v as i64).sum();
        let supply = resources.iter().map(|v| *v as i64).chain([all]);
        let enough = sums[1..]
            .iter()
            .zip(supply)
            .all(|(sum, supply)| *sum <= supply);
        (enough && sums[0] < NEVER).then_some(sums[0])
    }
}

struct Fill<'a> {
    model: &'a Model,
    least: &'a Least,
    sums: Vec<i64>,
    accept: &'a dyn Fn(&[u16]) -> bool,
    best: Option<Filling>,
    stack: Vec<u16>,
    counts: Vec<i32>,
}

impl Fill<'_> {
    // Every filler on the stack is accepted, so a finished one is too.
    //
    // Costs are not negative, so some cheapest filling has no spare filler: one of
    // its fillers always raises the first unmet skill, and branching on those is
    // complete. `last` is the skill and filler of the previous step: fillers for one
    // skill are taken in ascending order, so no combination is tried in two orders.
    fn run(&mut self, left: &mut [i32], cost: i64, last: (usize, usize)) {
        let (skills, fillers) = (self.model.skills, &self.model.fillers);
        let Some(skill) = left[..skills].iter().position(|value| *value < 0) else {
            self.best = Some(Filling {
                cost,
                fillers: self.stack.as_slice().into(),
            });
            return;
        };
        let Some(least) = self.least.cost(left, self.model.filled, &mut self.sums) else {
            return;
        };
        if self
            .best
            .as_ref()
            .is_some_and(|best| cost + least >= best.cost)
        {
            return;
        }
        let start = if last.0 == skill { last.1 } else { 0 };
        let usable = fillers.iter().zip(&self.counts).skip(start);
        let supply = usable.map(|(filler, used)| (filler.count - used) * filler.row[skill].max(0));
        if supply.sum::<i32>() < -left[skill] {
            return;
        }
        for (index, filler) in fillers.iter().enumerate().skip(start) {
            let cost = cost + filler.cost;
            if filler.row[skill] <= 0
                || self.counts[index] >= filler.count
                || self.best.as_ref().is_some_and(|best| cost >= best.cost)
            {
                continue;
            }
            place(filler, left, 1);
            if left[skills..].iter().all(|value| *value >= 0) {
                self.counts[index] += 1;
                self.stack.push(index as u16);
                if !filler.checked || (self.accept)(&self.stack) {
                    self.run(left, cost, (skill, index));
                }
                self.stack.pop();
                self.counts[index] -= 1;
            }
            place(filler, left, -1);
        }
    }
}

fn place(filler: &Filler, left: &mut [i32], sign: i32) {
    let (filled, resources) = left.split_at_mut(filler.row.len());
    for (left, value) in filled.iter_mut().zip(&filler.row) {
        *left += sign * value;
    }
    for (left, value) in resources.iter_mut().zip(&filler.takes) {
        *left -= sign * value;
    }
}

// The memo is looked up at every step and its keys are not hostile input, so a
// plain multiply hash is enough.
#[derive(Default)]
struct WordHasher(u64);

impl Hasher for WordHasher {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(word))
                .wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }

    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 32)
    }
}

fn gain(filler: &Filler, caps: &[i32], model: &Model, prices: &[i64]) -> i64 {
    let mut gain = -filler.cost * PRICE_UNIT;
    for ((value, cap), price) in filler.row.iter().zip(caps).zip(prices) {
        gain += *value.min(cap) as i64 * price;
    }
    for (value, price) in filler.takes.iter().zip(&prices[model.need.len()..]) {
        gain -= *value as i64 * price;
    }
    gain
}

// The LP works on scores divided by this, where one point of defense is 100.
const LP_SCALE: f64 = 1600.0;
// Outweighs any score even when a need is missed by a hundredth, so a tree whose
// LP has no solution ends up below the floor.
const PENALTY: f64 = 2e7;
// Any price gives a valid bound. This cap keeps the sums inside i64.
const MAX_PRICE: f64 = 4.0 * PENALTY;
const EPS: f64 = 1e-6;
const MAX_PIVOTS: usize = 400;

// Row prices from the LP relaxation, as integers in 1/PRICE_UNIT, and the items
// its solution uses. The caller charges for filler counts, so their own prices are
// not returned.
fn lp_prices(
    model: &Model,
    lists: &[List; PARTS],
    caps: &Caps,
) -> (Vec<i64>, Vec<(usize, u32, f64)>) {
    let need = model.need.len();
    let rows = model.width();
    // Score, part and item (None for a filler), and the row values.
    type Column = (f64, Option<(usize, u32)>, Vec<f64>);
    let mut columns: Vec<Column> = Vec::new();
    for (part, list) in lists.iter().enumerate() {
        for index in list.iter() {
            let Some(item) = model.parts[part].get(*index) else {
                continue;
            };
            let row = item.row.iter().zip(&caps.parts[part]);
            let row = row.map(|(value, cap)| *value.min(cap) as f64).collect();
            columns.push((item.score as f64 / LP_SCALE, Some((part, *index)), row));
        }
    }
    let first_filler = columns.len();
    for filler in &model.fillers {
        let mut row = vec![0.0; rows];
        for ((slot, value), cap) in row.iter_mut().zip(&filler.row).zip(&caps.fillers) {
            *slot = *value.min(cap) as f64;
        }
        for (slot, value) in row[need..].iter_mut().zip(&filler.takes) {
            *slot = -*value as f64;
        }
        columns.push((-(filler.cost as f64) / LP_SCALE, None, row));
    }

    // Only fillers in smaller numbers than the needs could take get a line.
    let mut scarce = Vec::new();
    for (index, filler) in model.fillers.iter().enumerate() {
        let missing = filler.row.iter().zip(&caps.fillers).take(model.skills);
        let useful = missing.filter(|(level, _)| **level > 0);
        let useful = useful.map(|(level, missing)| (missing + level - 1) / level);
        if useful.max().is_some_and(|useful| filler.count < useful) {
            scarce.push((first_filler + index, filler.count));
        }
    }

    // One line per row, part and scarce filler, each with a slack column; limits
    // come last.
    let lines = rows + PARTS + scarce.len();
    let limits = columns.len() + lines;
    let width = limits + 1;
    let mut table = vec![0.0; lines * width];
    let mut profit = vec![0.0; width];
    for (index, (score, part, row)) in columns.iter().enumerate() {
        profit[index] = *score;
        for (line, value) in row.iter().enumerate() {
            table[line * width + index] = -value;
        }
        if let Some((part, _)) = part {
            table[(rows + part) * width + index] = 1.0;
        }
    }
    for (line, (column, count)) in scarce.iter().enumerate() {
        let cells = &mut table[(rows + PARTS + line) * width..][..width];
        cells[*column] = 1.0;
        cells[limits] = *count as f64;
    }
    for (line, cells) in table.chunks_mut(width).enumerate() {
        cells[columns.len() + line] = 1.0;
        if line < need {
            cells[limits] = -model.need[line] as f64;
        } else if line < rows {
            cells[limits] = model.spare[line - need] as f64;
        } else if line < rows + PARTS {
            cells[limits] = 1.0;
        }
        // An unmet row starts with a penalty variable in the basis. Its column
        // never returns, so only its effect on the profit line is kept.
        if cells[limits] < 0.0 {
            for (cell, profit) in cells.iter_mut().zip(&mut profit) {
                *cell = -*cell;
                *profit += PENALTY * *cell;
            }
        }
    }
    let mut basis: Vec<usize> = (columns.len()..limits).collect();
    let mut pivot_line = vec![0.0; width];
    for _ in 0..MAX_PIVOTS {
        let mut enter = 0;
        for column in 1..limits {
            if profit[column] > profit[enter] {
                enter = column;
            }
        }
        let gain = profit[enter];
        if gain <= EPS {
            break;
        }
        let mut leave = None;
        let mut ratio = f64::INFINITY;
        for (line, cells) in table.chunks(width).enumerate() {
            if cells[enter] > EPS && cells[limits] / cells[enter] < ratio {
                ratio = cells[limits] / cells[enter];
                leave = Some(line);
            }
        }
        let Some(leave) = leave else {
            break;
        };
        let cells = &mut table[leave * width..][..width];
        basis[leave] = enter;
        let pivot = cells[enter];
        for (cell, copy) in cells.iter_mut().zip(&mut pivot_line) {
            *cell /= pivot;
            *copy = *cell;
        }
        for (line, cells) in table.chunks_mut(width).enumerate() {
            let factor = cells[enter];
            if line != leave && factor != 0.0 {
                for (cell, by) in cells.iter_mut().zip(&pivot_line) {
                    *cell -= factor * by;
                }
            }
        }
        for (cell, by) in profit.iter_mut().zip(&pivot_line) {
            *cell -= gain * by;
        }
    }
    let unit = LP_SCALE * PRICE_UNIT as f64;
    let prices = profit[columns.len()..][..rows]
        .iter()
        .map(|profit| ((-profit).clamp(0.0, MAX_PRICE) * unit).round() as i64)
        .collect();
    let shares = basis
        .iter()
        .zip(table.chunks(width))
        .filter_map(|(column, cells)| {
            let (part, item) = columns.get(*column)?.1?;
            Some((part, item, cells[limits]))
        })
        .collect();
    (prices, shares)
}
