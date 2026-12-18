//! Vendors: the stand-in server's side of the stock merchant window. A person with stock in the
//! zone file ([`super::data::VendorDef`], vanilla's `npc_vendor`) sells it, unlimited, for the
//! item's `buy_price` per `buy_count`, and buys anything from the pack with a `sell_price`.
//!
//! "Let me browse your goods" in the talk window (or talking to a vendor with nothing else to say)
//! lists the stock (`SMSG_LIST_INVENTORY`). The window's `CMSG_BUY_ITEM` and `CMSG_SELL_ITEM`
//! arrive through [`super::realm::serve`] as [`VendorRequests`] and are answered as vmangos would;
//! walking away closes the window.

use benilla_app::host::{ClientCommand, Guid, OfflineLink, RepairTables};
use benilla_protocol::messages::{buy_result, sell_result, ItemPushResult, VendorItem};
use benilla_protocol::SessionEvent;
use bevy::prelude::*;

use super::data::Zone;
use super::dialog::Dialog;
use super::hero::Hero;
use super::inventory::{BAG_PLAYER, EQUIP_END};
use super::npcs::Npc;
use super::realm::{self, Belongings, PLAYER_GUID};
use super::stockui::StockCalls;
use super::ui::Chronicle;
use super::units::flat;

/// Past this, yards, the merchant window closes.
const TRADE_REACH: f32 = 8.0;

/// A stock row with no limit (`SMSG_LIST_INVENTORY`'s and `SMSG_BUY_ITEM`'s count).
const UNLIMITED: u32 = 0xFFFF_FFFF;

/// Merchant requests from the client, queued by [`super::realm::serve`] for [`serve_shop`].
#[derive(Resource, Default)]
pub(super) struct VendorRequests(pub(super) Vec<ClientCommand>);

/// The vendor whose window is open, or opening.
#[derive(Resource, Default)]
pub(super) struct Shop {
    /// Listed in the client's object index; its stock goes out next frame.
    opening: Option<(Entity, u64, u32)>,
    /// `(entity, guid, creature entry)`.
    open: Option<(Entity, u64, u32)>,
}

impl Shop {
    pub(super) fn is_open(&self) -> bool {
        self.open.is_some() || self.opening.is_some()
    }

    /// The open vendor's guid.
    pub(super) fn guid(&self) -> Option<u64> {
        self.open.map(|(_, g, _)| g)
    }

    /// The open vendor's creature entry.
    pub(super) fn npc(&self) -> Option<u32> {
        self.open.map(|(_, _, n)| n)
    }

    fn end(&mut self, commands: &mut Commands, calls: &mut StockCalls) {
        if let Some((e, guid, _)) = self.open.take().or(self.opening.take()) {
            benilla_app::host::forget_local(commands, guid, e);
            calls.0.push("CloseMerchant()".into());
        }
    }
}

/// The stock rows, 1-based as the window numbers them.
fn rows(zone: &Zone, npc: u32) -> Vec<VendorItem> {
    let Some(v) = zone.vendor(npc) else {
        return Vec::new();
    };
    v.items
        .iter()
        .filter_map(|&entry| zone.item(entry))
        .enumerate()
        .map(|(i, d)| VendorItem {
            slot: i as u32 + 1,
            entry: d.entry,
            display_id: d.display,
            current_count: UNLIMITED,
            price: d.buy_price,
            max_durability: d.max_durability,
            buy_count: d.buy_count.max(1),
        })
        .collect()
}

/// Opens the vendor asked for, answers the window, and closes it when the hero walks off.
#[allow(clippy::too_many_arguments)]
pub(super) fn serve_shop(
    mut commands: Commands,
    link: Option<Res<OfflineLink>>,
    zone: Res<Zone>,
    mut requests: ResMut<VendorRequests>,
    mut shop: ResMut<Shop>,
    mut dialog: ResMut<Dialog>,
    mut b: ResMut<Belongings>,
    mut calls: ResMut<StockCalls>,
    mut chronicle: ResMut<Chronicle>,
    tables: Option<Res<RepairTables>>,
    hero: Query<&Transform, With<Hero>>,
    npcs: Query<(&Guid, &Transform, &Npc)>,
) {
    let send = |ev: SessionEvent| {
        if let Some(link) = &link {
            let _ = link.events.send(ev);
        }
    };
    let me = hero.single().ok().map(|t| t.translation);

    // The stock goes out a frame after the vendor was indexed.
    if let Some((e, guid, npc)) = shop.opening.take() {
        send(SessionEvent::VendorInventory {
            vendor: guid,
            items: rows(&zone, npc),
        });
        shop.open = Some((e, guid, npc));
    }

    if let Some(e) = dialog.trade.take() {
        if let Ok((guid, _, npc)) = npcs.get(e) {
            if zone.vendor(npc.entry).is_some() {
                shop.end(&mut commands, &mut calls);
                benilla_app::host::index_local(&mut commands, guid.0, e);
                shop.opening = Some((e, guid.0, npc.entry));
            }
        }
    }

    for cmd in std::mem::take(&mut requests.0) {
        let Some((_, open_guid, npc)) = shop.open else {
            continue;
        };
        match cmd {
            ClientCommand::BuyItem {
                vendor,
                entry,
                count,
            }
            | ClientCommand::BuyItemInSlot {
                vendor,
                entry,
                count,
                ..
            } => {
                let verdict = if vendor == open_guid {
                    buy(&zone, npc, entry, count, &mut b)
                } else {
                    Err(Fail::Buy(buy_result::CANT_FIND_ITEM))
                };
                match verdict {
                    Ok(Bought {
                        change,
                        row,
                        given,
                        price,
                    }) => {
                        for ev in realm::change_events(&change, &b, &zone) {
                            send(ev);
                        }
                        send(realm::money_event(b.money));
                        send(SessionEvent::ObjectUpdateEnd);
                        send(SessionEvent::VendorBuyResult {
                            vendor,
                            slot: row,
                            new_count: UNLIMITED,
                            purchase_count: given,
                        });
                        let at = change.created.first().map(|(s, _)| *s).or_else(|| {
                            change
                                .recounted
                                .first()
                                .and_then(|st| b.inv.slot_of(st.guid))
                        });
                        send(SessionEvent::ItemPushResult(ItemPushResult {
                            player_guid: PLAYER_GUID,
                            from_npc: true,
                            created: false,
                            show_in_chat: true,
                            bag_slot: BAG_PLAYER,
                            item_slot: at.map_or(0, u32::from),
                            item_entry: entry,
                            suffix_factor: 0,
                            random_property_id: 0,
                            count: given,
                        }));
                        let name = zone.item(entry).map_or("it", |d| d.name.as_str());
                        chronicle.say(
                            format!("You buy {name} for {}.", super::loot::coins(price)),
                            0xF2CF6B,
                        );
                    }
                    Err(f) => send(f.event(vendor, entry, 0)),
                }
            }
            ClientCommand::SellItem {
                vendor,
                item_guid,
                count,
            } => {
                let verdict = if vendor == open_guid {
                    sell(&zone, item_guid, count, &mut b)
                } else {
                    Err(Fail::Sell(sell_result::CANT_FIND_VENDOR))
                };
                match verdict {
                    Ok((change, earned)) => {
                        for ev in realm::change_events(&change, &b, &zone) {
                            send(ev);
                        }
                        send(realm::money_event(b.money));
                        send(SessionEvent::ObjectUpdateEnd);
                        chronicle.say(
                            format!("You sell for {}.", super::loot::coins(earned)),
                            0xF2CF6B,
                        );
                        chronicle.cue(super::sounds::LOOT);
                    }
                    Err(f) => send(f.event(vendor, 0, item_guid)),
                }
            }
            // Mending: one item, or (guid 0) everything. Success has no answer packet.
            ClientCommand::RepairItem { vendor, item_guid } => {
                let repairs = vendor == open_guid && zone.vendor(npc).is_some_and(|v| v.repair);
                if !repairs {
                    continue;
                }
                match super::durability::repair(tables.as_deref(), &zone, &mut b, item_guid) {
                    Ok((bill, mended)) => {
                        if mended.is_empty() {
                            continue;
                        }
                        for st in &mended {
                            send(realm::durability_event(st, &zone));
                        }
                        send(realm::money_event(b.money));
                        send(SessionEvent::ObjectUpdateEnd);
                        chronicle.say(
                            format!("Repaired for {}.", super::loot::coins(bill)),
                            0xF2CF6B,
                        );
                    }
                    Err(bill) => chronicle.say(
                        format!(
                            "Repairs cost {}; you have {}.",
                            super::loot::coins(bill),
                            super::loot::coins(b.money)
                        ),
                        0xFF6A5A,
                    ),
                }
            }
            _ => {}
        }
    }

    // Walking off closes the window.
    if let Some((e, _, _)) = shop.open {
        let near = npcs.get(e).is_ok_and(|(_, tf, _)| {
            me.is_some_and(|m| flat(tf.translation - m).length() <= TRADE_REACH)
        });
        if !near {
            shop.end(&mut commands, &mut calls);
        }
    }
}

/// A purchase that went through.
struct Bought {
    change: super::inventory::Change,
    /// The stock row, 1-based.
    row: u32,
    /// Items given.
    given: u32,
    /// Copper paid.
    price: u32,
}

/// Why a purchase or sale was refused, as its answer carries it.
#[derive(Debug, PartialEq)]
enum Fail {
    Buy(u8),
    Sell(u8),
    /// The pack: an `EQUIP_ERR_*` code.
    Pack(u8),
}

impl Fail {
    fn event(&self, vendor: u64, entry: u32, item_guid: u64) -> SessionEvent {
        match *self {
            Fail::Buy(reason) => SessionEvent::VendorBuyFailed {
                vendor,
                item_entry: entry,
                reason,
            },
            Fail::Sell(reason) => SessionEvent::VendorSellFailed {
                vendor,
                item_guid,
                reason,
            },
            Fail::Pack(reason) => SessionEvent::InventoryFailure {
                reason,
                required_level: None,
                item_guid,
                item2_guid: 0,
                bag_slot: BAG_PLAYER,
            },
        }
    }
}

/// `count` lots of `entry`: `buy_count` each, for `buy_price` each (vmangos `BuyItemFromVendor`).
fn buy(zone: &Zone, npc: u32, entry: u32, count: u8, b: &mut Belongings) -> Result<Bought, Fail> {
    let row = zone
        .vendor(npc)
        .and_then(|v| {
            v.items
                .iter()
                .filter(|e| zone.item(**e).is_some())
                .position(|e| *e == entry)
        })
        .ok_or(Fail::Buy(buy_result::CANT_FIND_ITEM))?;
    let d = zone
        .item(entry)
        .ok_or(Fail::Buy(buy_result::CANT_FIND_ITEM))?;
    let lots = u32::from(count.max(1));
    let price = d.buy_price.saturating_mul(lots);
    if b.money < price {
        return Err(Fail::Buy(buy_result::NOT_ENOUGH_MONEY));
    }
    let given = d.buy_count.max(1) * lots;
    let change = b
        .inv
        .add(&zone.0.item, entry, given)
        .map_err(|r| Fail::Pack(r.code))?;
    b.money -= price;
    b.dirty = true;
    b.rev += 1;
    Ok(Bought {
        change,
        row: row as u32 + 1,
        given,
        price,
    })
}

/// Sells `count` of the stack (0: all of it) for its `sell_price` each.
fn sell(
    zone: &Zone,
    item_guid: u64,
    count: u8,
    b: &mut Belongings,
) -> Result<(super::inventory::Change, u32), Fail> {
    let slot = b
        .inv
        .slot_of(item_guid)
        .ok_or(Fail::Sell(sell_result::CANT_FIND_ITEM))?;
    if slot < EQUIP_END {
        return Err(Fail::Sell(sell_result::CANT_SELL_ITEM));
    }
    let st = b
        .inv
        .get(slot)
        .ok_or(Fail::Sell(sell_result::CANT_FIND_ITEM))?;
    let price = zone.item(st.entry).map_or(0, |d| d.sell_price);
    if price == 0 {
        return Err(Fail::Sell(sell_result::CANT_SELL_ITEM));
    }
    let n = match u32::from(count) {
        0 => st.count,
        c => c.min(st.count),
    };
    let change = b
        .inv
        .destroy(slot, n)
        .map_err(|_| Fail::Sell(sell_result::CANT_SELL_ITEM))?;
    let earned = price.saturating_mul(n);
    b.money = b.money.saturating_add(earned);
    b.dirty = true;
    b.rev += 1;
    Ok((change, earned))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::PACK_FIRST;

    fn zone() -> Zone {
        let text = r#"
name = "Test"
map = 0
start = [0, 0, 0]

[[item]]
entry = 4540
name = "Tough Hunk of Bread"
class = 0
subclass = 0
display = 6399
quality = 1
inventory_type = 0
buy_price = 25
sell_price = 1
stackable = 20
buy_count = 5

[[item]]
entry = 7073
name = "Broken Fang"
class = 15
subclass = 0
display = 6630
quality = 0
inventory_type = 0
sell_price = 6
stackable = 5

[[vendor]]
npc = 152
items = [4540, 99999]
"#;
        Zone(toml::from_str(text).unwrap())
    }

    fn purse(money: u32) -> Belongings {
        Belongings::new(
            super::super::inventory::Inventory::default(),
            "T".into(),
            money,
        )
    }

    #[test]
    fn a_purchase_is_a_lot_of_buy_count_for_buy_price() {
        let zone = zone();
        let mut b = purse(60);
        let got = buy(&zone, 152, 4540, 2, &mut b).unwrap();
        assert_eq!((got.row, got.given, got.price), (1, 10, 50));
        assert_eq!(b.money, 10);
        assert_eq!(b.inv.get(PACK_FIRST).map(|s| s.count), Some(10));
        assert_eq!(
            buy(&zone, 152, 4540, 1, &mut b).err(),
            Some(Fail::Buy(buy_result::NOT_ENOUGH_MONEY))
        );
        // Not on this vendor's list.
        assert_eq!(
            buy(&zone, 152, 7073, 1, &mut purse(100)).err(),
            Some(Fail::Buy(buy_result::CANT_FIND_ITEM))
        );
    }

    #[test]
    fn a_sale_pays_sell_price_per_item() {
        let zone = zone();
        let mut b = purse(0);
        b.inv.add(&zone.0.item, 7073, 2).unwrap();
        let guid = b.inv.get(PACK_FIRST).unwrap().guid;
        let (_, earned) = sell(&zone, guid, 0, &mut b).unwrap();
        assert_eq!((earned, b.money), (12, 12));
        assert!(b.inv.get(PACK_FIRST).is_none());
        assert_eq!(
            sell(&zone, guid, 0, &mut b).err(),
            Some(Fail::Sell(sell_result::CANT_FIND_ITEM))
        );
    }
}
