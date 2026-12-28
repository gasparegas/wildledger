//! Cards from your own decks, which the scan uses to recognise the collection.
use crate::account::Deck;
use crate::cards::Card;
use indexmap::IndexMap;
use std::cmp::Reverse;
use std::collections::HashMap;

const PATTERNS: usize = 16;

/// Card id -> (most copies in one deck, number of decks using it).
pub fn reference_cards(decks: &[Deck], cards: &IndexMap<u32, Card>) -> IndexMap<u32, (i64, i64)> {
    let mut result: IndexMap<u32, (i64, i64)> = IndexMap::new();
    for deck in decks {
        let mut in_deck: IndexMap<u32, i64> = IndexMap::new();
        for counts in deck.zones.values() {
            for (id, qty) in counts {
                *in_deck.entry(*id).or_insert(0) += qty;
            }
        }
        for (id, qty) in in_deck {
            if qty > 0 && cards.get(&id).is_some_and(|c| c.rarity != "basic") {
                let entry = result.entry(id).or_insert((0, 0));
                *entry = (entry.0.max(qty.min(4)), entry.1 + 1);
            }
        }
    }
    result
}

/// Four-ofs are owned exactly four times; prefer the common, widely used ones.
pub fn search_ids(refs: &IndexMap<u32, (i64, i64)>, cards: &IndexMap<u32, Card>) -> Vec<u32> {
    let cheap: HashMap<&str, u8> = [("common", 0), ("uncommon", 1)].into();
    let mut ids: Vec<u32> = refs.iter().filter(|(_, (most, _))| *most == 4).map(|(id, _)| *id).collect();
    ids.sort_by_key(|id| (Reverse(refs[id].1), cheap.get(cards[id].rarity).copied().unwrap_or(2), Reverse(*id)));
    ids.truncate(PATTERNS);
    ids
}
