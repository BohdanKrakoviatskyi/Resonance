//! `lib/moduleLayout.ts` and `ui/modules/dragTarget.ts`: two shown columns, then two hidden.

/// Columns of the profile; the hidden section has as many.
pub const MODULE_COLUMNS: usize = 2;

/// Module keys, top to bottom in each column.
pub type ModuleLayout = Vec<Vec<String>>;

/// Deals the keys left and right in order; nothing hidden.
pub fn default_layout(keys: &[&str]) -> ModuleLayout {
    (0..MODULE_COLUMNS * 2)
        .map(|column| {
            keys.iter()
                .enumerate()
                .filter(|(ix, _)| column < MODULE_COLUMNS && ix % MODULE_COLUMNS == column)
                .map(|(_, key)| (*key).to_owned())
                .collect()
        })
        .collect()
}

/// The saved order without what no longer exists, with new modules on the shorter column.
pub fn reconcile(saved: &[Vec<String>], keys: &[&str]) -> ModuleLayout {
    if saved.is_empty() {
        return default_layout(keys);
    }
    let mut placed: Vec<&str> = Vec::new();
    let mut next: ModuleLayout = (0..MODULE_COLUMNS * 2)
        .map(|column| {
            saved
                .get(column)
                .into_iter()
                .flatten()
                .filter(|key| {
                    let fresh = keys.contains(&key.as_str()) && !placed.contains(&key.as_str());
                    if fresh {
                        placed.push(key);
                    }
                    fresh
                })
                .cloned()
                .collect()
        })
        .collect();
    for key in keys.iter().filter(|key| !placed.contains(*key)) {
        let shortest = (0..MODULE_COLUMNS)
            .min_by_key(|column| next[*column].len())
            .unwrap_or(0);
        next[shortest].push((*key).to_owned());
    }
    next
}

/// Deals a lone shown column across both sides.
pub fn balance(layout: ModuleLayout) -> ModuleLayout {
    let filled: Vec<&Vec<String>> = layout
        .iter()
        .take(MODULE_COLUMNS)
        .filter(|column| !column.is_empty())
        .collect();
    let [keys] = filled.as_slice() else {
        return layout;
    };
    if keys.len() < 2 {
        return layout;
    }
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    let mut next = default_layout(&keys);
    for column in MODULE_COLUMNS..layout.len().min(MODULE_COLUMNS * 2) {
        next[column].clone_from(&layout[column]);
    }
    next
}

/// Whether the module sits in the hidden section.
pub fn is_hidden(layout: &[Vec<String>], key: &str) -> bool {
    layout
        .iter()
        .skip(MODULE_COLUMNS)
        .any(|column| column.iter().any(|k| k == key))
}

/// The module moved to the same column of the other section (profile <-> hidden).
pub fn toggled(layout: &[Vec<String>], key: &str) -> Option<ModuleLayout> {
    let (from, _) = locate(layout, key)?;
    let to = (from + MODULE_COLUMNS) % (MODULE_COLUMNS * 2);
    move_to_column_end(layout, key, to)
}

fn locate(layout: &[Vec<String>], key: &str) -> Option<(usize, usize)> {
    layout
        .iter()
        .enumerate()
        .find_map(|(column, keys)| keys.iter().position(|k| k == key).map(|row| (column, row)))
}

fn without(layout: &[Vec<String>], key: &str) -> ModuleLayout {
    layout
        .iter()
        .map(|column| column.iter().filter(|k| *k != key).cloned().collect())
        .collect()
}

/// The two modules trade places.
pub fn swap(layout: &[Vec<String>], a: &str, b: &str) -> ModuleLayout {
    let mut next = layout.to_vec();
    if let (Some(from), Some(to)) = (locate(layout, a), locate(layout, b))
        && a != b
    {
        next[from.0][from.1] = b.to_owned();
        next[to.0][to.1] = a.to_owned();
    }
    next
}

/// The module moved to the bottom of `column`.
pub fn move_to_column_end(
    layout: &[Vec<String>],
    key: &str,
    column: usize,
) -> Option<ModuleLayout> {
    locate(layout, key)?;
    if column >= layout.len() {
        return None;
    }
    let mut next = without(layout, key);
    next[column].push(key.to_owned());
    Some(next)
}

/// The module moved just above `target`.
pub fn insert_before(layout: &[Vec<String>], key: &str, target: &str) -> ModuleLayout {
    if key == target || locate(layout, key).is_none() {
        return layout.to_vec();
    }
    let mut next = without(layout, key);
    match locate(&next, target) {
        Some((column, row)) => {
            next[column].insert(row, key.to_owned());
            next
        }
        None => layout.to_vec(),
    }
}

/// A rectangle in window pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rect {
    fn holds(&self, x: f32, y: f32) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }
}

/// What the pointer is over while a module is dragged.
pub struct PointerOver<'a> {
    pub dragged: &'a str,
    pub x: f32,
    pub y: f32,
    /// The layout when the drag began, and the one shown now.
    pub start: &'a [Vec<String>],
    pub current: &'a [Vec<String>],
    pub swapped_with: Option<&'a str>,
    pub cards: &'a [(String, Rect)],
    pub grid: Rect,
    pub hidden_zone: Option<Rect>,
}

/// Where a drop here would put the module.
#[derive(Clone, Debug, PartialEq)]
pub struct DragTarget {
    pub id: String,
    pub layout: ModuleLayout,
    pub swapped_with: Option<String>,
}

fn column_under(state: &PointerOver, first: usize) -> Option<usize> {
    let width = (state.grid.right - state.grid.left) / MODULE_COLUMNS as f32;
    let column = ((state.x - state.grid.left) / width).floor();
    (column >= 0. && column < MODULE_COLUMNS as f32).then(|| first + column as usize)
}

fn below_column(state: &PointerOver, column: usize) -> bool {
    let bottom = state.current.get(column).map_or(0., |keys| {
        keys.iter()
            .filter(|key| *key != state.dragged)
            .filter_map(|key| state.cards.iter().find(|(k, _)| k == key))
            .fold(0f32, |max, (_, rect)| max.max(rect.bottom))
    });
    state.y > bottom
}

fn tail_under(state: &PointerOver) -> Option<usize> {
    if let Some(zone) = state.hidden_zone {
        if zone.holds(state.x, state.y) {
            let column = column_under(state, MODULE_COLUMNS)?;
            let entering = !is_hidden(state.current, state.dragged);
            return (entering || below_column(state, column)).then_some(column);
        }
        if state.y >= zone.top {
            return None;
        }
    }
    column_under(state, 0).filter(|column| below_column(state, *column))
}

/// `findDragTarget`.
pub fn find_drag_target(state: &PointerOver) -> Option<DragTarget> {
    let over_own = state
        .cards
        .iter()
        .any(|(key, rect)| key == state.dragged && rect.holds(state.x, state.y));
    if over_own {
        return None;
    }
    let under = state
        .cards
        .iter()
        .find(|(key, rect)| key != state.dragged && rect.holds(state.x, state.y));
    if let Some((card, _)) = under {
        if is_hidden(state.start, state.dragged) != is_hidden(state.start, card) {
            return Some(DragTarget {
                id: card.clone(),
                layout: insert_before(state.start, state.dragged, card),
                swapped_with: None,
            });
        }
        let restoring = state.swapped_with == Some(card.as_str());
        return Some(DragTarget {
            id: card.clone(),
            layout: if restoring {
                state.start.to_vec()
            } else {
                swap(state.start, state.dragged, card)
            },
            swapped_with: (!restoring).then(|| card.clone()),
        });
    }
    let column = tail_under(state)?;
    Some(DragTarget {
        id: format!("column-{column}"),
        layout: move_to_column_end(state.start, state.dragged, column)?,
        swapped_with: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: [&str; 5] = ["tracks", "artists", "pinned", "recent", "repeat"];

    fn layout(columns: &[&[&str]]) -> ModuleLayout {
        columns
            .iter()
            .map(|column| column.iter().map(|k| (*k).to_owned()).collect())
            .collect()
    }

    #[test]
    fn deals_and_balances() {
        assert_eq!(
            default_layout(&KEYS),
            layout(&[
                &["tracks", "pinned", "repeat"],
                &["artists", "recent"],
                &[],
                &[]
            ])
        );
        assert_eq!(
            balance(layout(&[&[], &["a", "b", "c"], &["h"], &[]])),
            layout(&[&["a", "c"], &["b"], &["h"], &[]])
        );
        let both = layout(&[&["a", "b"], &["c"], &[], &[]]);
        assert_eq!(balance(both.clone()), both);
    }

    #[test]
    fn reconciles_the_saved_order() {
        let saved = layout(&[&["recent", "gone"], &["tracks", "artists", "pinned"]]);
        assert_eq!(
            reconcile(&saved, &KEYS),
            layout(&[
                &["recent", "repeat"],
                &["tracks", "artists", "pinned"],
                &[],
                &[]
            ])
        );
    }

    #[test]
    fn moves_between_sections() {
        let start = default_layout(&KEYS);
        let hidden = toggled(&start, "pinned").unwrap();
        assert!(is_hidden(&hidden, "pinned"));
        assert_eq!(hidden[2], ["pinned"]);
        assert_eq!(
            insert_before(&hidden, "recent", "pinned"),
            layout(&[
                &["tracks", "repeat"],
                &["artists"],
                &["recent", "pinned"],
                &[]
            ])
        );
        assert_eq!(swap(&start, "artists", "repeat")[1], ["repeat", "recent"]);
    }

    #[test]
    fn a_card_under_the_pointer_swaps_and_swaps_back() {
        let start = layout(&[&["a"], &["b"], &[], &[]]);
        let rect = |left: f32| Rect {
            left,
            top: 0.,
            right: left + 100.,
            bottom: 50.,
        };
        let cards = vec![("a".to_owned(), rect(0.)), ("b".to_owned(), rect(110.))];
        let mut over = PointerOver {
            dragged: "a",
            x: 150.,
            y: 20.,
            start: &start,
            current: &start,
            swapped_with: None,
            cards: &cards,
            grid: Rect {
                left: 0.,
                top: 0.,
                right: 210.,
                bottom: 50.,
            },
            hidden_zone: None,
        };
        let target = find_drag_target(&over).unwrap();
        assert_eq!(target.layout, layout(&[&["b"], &["a"], &[], &[]]));
        over.swapped_with = Some("b");
        assert_eq!(find_drag_target(&over).unwrap().layout, start);
        (over.x, over.y) = (20., 200.);
        assert_eq!(find_drag_target(&over).unwrap().id, "column-0");
    }
}
