# The zones scripts/hearthmoor-export.ps1 knows, one entry per zone, read with
# Import-PowerShellDataFile. Adding a zone is an entry here, nothing else: the export writes
# hearthmoor-data/<key>.toml and the game loads every .toml in that folder.
#
# Every key is required; an empty list is `@()`. Creatures are picked by position (VMaNGOS's
# `creature` table has no zone column): a spawn counts when it lies on `map` within `radius` of
# (`x`, `y`). `scripts/hearthmoor-export.ps1 -Discover <key>` lists what lives inside that circle,
# to fill in the entry lists of a new zone.
#
#   name     the zone's name, shown in the game
#   map      Map.dbc id
#   x, y     centre of the zone, WoW coordinates
#   radius   yards from the centre
#   entries  hostile creature_template entries exported with their spawns inside the circle
#   named    named foes (entries), taken wherever they stand on the map
#   npcs     friendly people (entries), exported with their spots inside the circle
#   vendors  the people among npcs whose npc_vendor stock is exported
#   start    where the hero starts, WoW coordinates (only the start zone's is used)
#   items    item_template entries the hero starts with or earns, beyond loot and vendor stock
#
# Optional (Mining and Blacksmithing; leave out for none):
#
#   objects       gameobject_template entries exported with their spawns inside the circle
#   focus_names   name fragments of spell-focus objects (forges, anvils) found inside the circle
#   trade_items   item_template entries of trade goods
#   trade_names   item names some spell creates (recipe products), looked up by name
#   vendor_extra  @(@{ npc = <entry>; items = @(...) }): goods appended to a vendor's stock
@{
    northshire = @{
        name = 'Northshire Valley'; map = 0; x = -8900; y = -170; radius = 330
        # Kobold Vermin, Young Wolf, Timber Wolf, Kobold Worker, Kobold Laborer, Defias Thug
        entries = @(6, 299, 69, 257, 80, 38)
        # Named foes, taken wherever they stand on the map: Garrick Padfoot.
        named = @(103)
        # People: Deputy Willem, Marshal McBride, Llane Beshere, Eagan Peltskinner, Janos
        # Hammerknuckle, Godric Rothgar, Dermot Johns, Brother Danil, Merissa Stilwell, Milly
        # Osworth, Dane Winslow, Drusilla La Salle, Jorik Kerridan, Priestess Anetta, Brother
        # Sammuel, Brother Paxton, Khelden Bremen, Northshire Guard, Northshire Peasant.
        npcs = @(823, 197, 911, 196, 78, 1213, 190, 152, 11940, 9296, 6373, 459, 915, 375, 925, 951, 198, 1642, 11260)
        # Vendors among them, whose npc_vendor stock is exported: Janos Hammerknuckle (weapons),
        # Brother Danil (food and drink), Dermot Johns (cloth and leather), Godric Rothgar (mail).
        vendors = @(78, 152, 190, 1213)
        start = @(-8949.95, -132.49, 83.53)
        # Items the hero starts with or earns: a human warrior's starting kit (playercreateinfo_item),
        # then Northshire's own quest rewards and the elite Garrick's drops (1917 Jeweled Dagger, 2961
        # Burnt Leather Vest, 2962 Burnt Leather Breeches).
        items = @(25, 38, 39, 40, 2362, 6070, 11192, 80, 1161, 6076, 3070, 2186, 60, 6078, 1917, 2961, 2962)
        # Game objects exported by entry: Copper Vein; the herbs Silverleaf, Peacebloom, Earthroot.
        objects = @(1731, 1617, 1618, 1619)
        # Also every spell-focus object (gameobject_template type 8) spawned within the zone radius
        # whose name contains one of these: the forges and anvils a smith works at.
        focus_names = @('Forge', 'Anvil')
        # Trade items by entry: Mining Pick, Copper Ore, Copper Bar; the herbs Silverleaf, Peacebloom,
        # Earthroot; Alchemy's Empty Vial, Minor Healing Potion, Elixir of Lion's Strength, Elixir of
        # Minor Defense.
        trade_items = @(2901, 2770, 2840, 765, 2447, 2449, 3371, 118, 2454, 5997)
        # Trade items by name: what the earliest Blacksmithing recipes that use Copper Bars make. A
        # weapon or armor of that name that some spell creates (the recipe's product).
        trade_names = @('Copper Dagger', 'Copper Mace', 'Copper Chain Vest', 'Rough Copper Vest')
        # Goods a vendor holds that npc_vendor does not list: Brother Danil, the valley's general
        # goods, carries the Mining Pick and Empty Vials. Appended to that vendor's stock.
        vendor_extra = @(@{ npc = 152; items = @(2901, 3371) })
    }

    # A new zone, with every key (copy it, uncomment it, fill it in):
    #
    # elwynn = @{
    #     name = 'Elwynn Forest'; map = 0; x = 0; y = 0; radius = 0
    #     entries = @()
    #     named = @()
    #     npcs = @()
    #     vendors = @()
    #     start = @(0, 0, 0)
    #     items = @()
    # }
}
