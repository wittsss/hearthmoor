//! The hero's gear: a few tiers, each a look (the client's own item models) and a bonus. Quests
//! hand out tiers; the hero wears the best one earned.

use super::units::Weapon;

pub(super) struct GearTier {
    pub(super) weapon: &'static str,
    pub(super) shield: Option<&'static str>,
    /// Virtual items the hero holds: see [`Weapon`].
    pub(super) items: &'static [Weapon],
    /// Added to every swing.
    pub(super) damage: f32,
    /// Share of every blow the shield turns aside.
    pub(super) block: f32,
}

impl GearTier {
    /// "Militia Shortsword & Worn Wooden Shield".
    pub(super) fn describe(&self) -> String {
        match self.shield {
            Some(s) => format!("{} & {s}", self.weapon),
            None => self.weapon.to_string(),
        }
    }
}

/// `ItemDisplayInfo` ids and item fields as `item_template` has them: Worn Shortsword (1542),
/// Militia Shortsword (1544) and Worn Wooden Shield (18730), then a guardsman's longsword (7483)
/// and the Stormwind lion shield (2080).
const TIERS: [GearTier; 3] = [
    GearTier {
        weapon: "Worn Shortsword",
        shield: None,
        items: &[(0, 1542, 2, 7, 1, 21, 3)],
        damage: 0.0,
        block: 0.0,
    },
    GearTier {
        weapon: "Militia Shortsword",
        shield: Some("Worn Wooden Shield"),
        items: &[(0, 1544, 2, 7, 1, 21, 3), (1, 18730, 4, 6, 1, 14, 4)],
        damage: 3.0,
        block: 0.04,
    },
    GearTier {
        weapon: "Guardsman's Longsword",
        shield: Some("Lion-Crest Shield"),
        items: &[(0, 7483, 2, 7, 1, 13, 3), (1, 2080, 4, 6, 1, 14, 4)],
        damage: 7.0,
        block: 0.10,
    },
];

pub(super) fn tier(t: u8) -> Option<&'static GearTier> {
    TIERS.get(usize::from(t))
}

/// The tier, or the plainest when out of range.
pub(super) fn worn(t: u8) -> &'static GearTier {
    tier(t).unwrap_or(&TIERS[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_only_get_better() {
        for w in TIERS.windows(2) {
            assert!(w[1].damage > w[0].damage);
            assert!(w[1].block >= w[0].block);
        }
        assert!(tier(3).is_none());
        assert_eq!(worn(9).weapon, TIERS[0].weapon);
    }
}
