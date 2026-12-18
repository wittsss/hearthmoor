# Exports zones' creatures and people from a local VMaNGOS world database into the TOML files
# Hearthmoor reads at runtime (hearthmoor-data/<zone>.toml, gitignored: VMaNGOS data is GPL and
# stays out of this repository). The zones are defined in scripts/zones.psd1; the game loads every
# .toml in that folder, so a new zone is an entry there and a run of this script.
#
#   scripts/hearthmoor-export.ps1                       # every zone in zones.psd1, root password from the creds file
#   scripts/hearthmoor-export.ps1 -Zone northshire      # one zone
#   scripts/hearthmoor-export.ps1 -Credentials <file>   # a file with a "password: <pw>" line
#   scripts/hearthmoor-export.ps1 -Discover elwynn      # list what spawns in that zone's circle; writes nothing
#
# It also writes the zone's game objects (Copper Vein, forges, anvils) and the Mining and
# Blacksmithing trade items.
#
# Per template it writes the levels it spawns at, with health and swing damage per level computed
# the way VMaNGOS does: creature_classlevelstats by unit class and level, times the template's
# multipliers; a swing is (melee_damage + attack_power / 14) * attack_time.
param(
    [string]$Zone = 'all',
    [string]$Discover = '',
    [string]$Credentials = 'F:\vmangos-server\db-credentials.txt',
    [string]$Mariadb = 'C:\Program Files\MariaDB 13.1\bin\mariadb.exe',
    [string]$DbHost = '127.0.0.1',
    [string]$Database = 'mangos'
)
$ErrorActionPreference = 'Stop'

# The zones the export knows: a map, a centre and radius in WoW coordinates, and the creature
# entries that live there. See zones.psd1 for every key.
$zones = Import-PowerShellDataFile (Join-Path $PSScriptRoot 'zones.psd1')
if ($zones.ContainsKey('all')) { throw "zones.psd1: 'all' is reserved for -Zone all" }

# The keys a zone's entry must hold, checked before any query runs.
function Assert-ZoneKeys([string]$Key, $z, [string[]]$Need) {
    if ($z -isnot [hashtable]) { throw "zones.psd1: '$Key' is not a table" }
    $missing = @($Need | Where-Object { -not $z.ContainsKey($_) })
    if ($missing.Count -gt 0) { throw "zones.psd1: zone '$Key' lacks $($missing -join ', ')" }
}

$env:MYSQL_PWD = (Select-String $Credentials -Pattern '^password: (.+)$').Matches[0].Groups[1].Value
# Always a list of rows, each a string array: PowerShell unrolls a lone row into its columns.
function Invoke-Query([string]$sql) {
    $rows = & $Mariadb -h $DbHost -u root -N -B $Database -e $sql
    if ($LASTEXITCODE -ne 0) { throw "query failed: $sql" }
    $list = [Collections.Generic.List[string[]]]::new()
    foreach ($r in @($rows)) { if ($r) { $list.Add([string[]]($r -split "`t")) } }
    return , $list
}
$inv = [Globalization.CultureInfo]::InvariantCulture
function Format-Num($v) { ([double]$v).ToString('0.###', $inv) }
function Format-Str([string]$s) { '"' + ($s -replace '\\', '\\' -replace '"', '\"') + '"' }
# An id list for `IN (...)`; NULL, which matches nothing, when the list is empty.
function Join-Ids($ids) { if (@($ids).Count -eq 0) { 'NULL' } else { @($ids) -join ',' } }

# Lists every creature template with a spawn in the zone's circle (map, centre, radius), for filling
# in a new zone's entry lists. The `creature` table has no zone column, so the circle is the zone.
function Show-Discovery([string]$ZoneKey, $z) {
    Assert-ZoneKeys $ZoneKey $z @('map', 'x', 'y', 'radius')
    # VMaNGOS builds differ: one `faction` column, or the older `faction_A`. Take whichever is there.
    $col = Invoke-Query "SELECT COLUMN_NAME FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'creature_template' AND COLUMN_NAME IN ('faction', 'faction_A') ORDER BY COLUMN_NAME = 'faction' DESC LIMIT 1;"
    if ($col.Count -eq 0) { throw "creature_template has neither a faction nor a faction_A column" }
    $faction = $col[0][0]
    $rows = Invoke-Query @"
SELECT t.entry, t.name, t.level_min, t.level_max, t.npc_flags, t.$faction, COUNT(*),
       EXISTS(SELECT 1 FROM npc_vendor v WHERE v.entry = t.entry)
FROM creature c
JOIN creature_template t ON t.entry = c.id
  AND t.patch = (SELECT MAX(p.patch) FROM creature_template p WHERE p.entry = t.entry)
WHERE c.map = $($z.map) AND c.patch_max >= 10
  AND SQRT(POW(c.position_x - ($($z.x)), 2) + POW(c.position_y - ($($z.y)), 2)) < $($z.radius)
GROUP BY t.entry, t.name, t.level_min, t.level_max, t.npc_flags, t.$faction
ORDER BY t.level_min, t.entry;
"@
    $spawnTotal = 0
    $report = foreach ($r in $rows) {
        $spawnTotal += [int]$r[6]
        [pscustomobject][ordered]@{
            Entry    = [int]$r[0]
            Name     = $r[1]
            Level    = if ($r[2] -eq $r[3]) { $r[2] } else { "$($r[2])-$($r[3])" }
            NpcFlags = '0x{0:x}' -f [long]$r[4]
            Faction  = $r[5]
            Spawns   = [int]$r[6]
            Vendor   = if ($r[7] -ne '0') { 'yes' } else { '' }
        }
    }
    "$ZoneKey : map $($z.map), within $($z.radius) yards of ($($z.x), $($z.y)): $($rows.Count) creature types, $spawnTotal spawns"
    if ($rows.Count -gt 0) { ($report | Format-Table -AutoSize | Out-String -Width 200).TrimEnd() }
}

# Writes hearthmoor-data/<zone>.toml for one zone of zones.psd1. The queries and the number
# formatting are the file's contract with the game: change them and every zone's output changes.
# (The here-strings below stay at column 0: PowerShell wants their closing mark there.)
function Export-Zone([string]$ZoneKey, $z) {
    Assert-ZoneKeys $ZoneKey $z @('name', 'map', 'x', 'y', 'radius', 'entries', 'named', 'npcs', 'vendors', 'start', 'items')
    $named = Join-Ids $z.named
    $ids = Join-Ids (@($z.entries) + @($z.named))
    $out = [Text.StringBuilder]::new()
    [void]$out.AppendLine("# Generated by scripts/hearthmoor-export.ps1 from a VMaNGOS world database. Do not edit;")
    [void]$out.AppendLine("# do not commit (VMaNGOS data is GPL). Re-run the script to refresh.")
    [void]$out.AppendLine("name = $(Format-Str $z.name)")
    [void]$out.AppendLine("map = $($z.map)")
    [void]$out.AppendLine("start = [$(($z.start | ForEach-Object { Format-Num $_ }) -join ', ')]")
    [void]$out.AppendLine()

    $lootIds = @{}
    $loot = [Text.StringBuilder]::new()
    $templates = Invoke-Query @"
SELECT t.entry, t.name, t.level_min, t.level_max, t.unit_class, t.display_id1, t.display_id2,
       t.display_id3, t.display_id4, t.display_scale1, t.base_attack_time, t.health_multiplier,
       t.damage_multiplier, t.speed_walk, t.speed_run, t.type, t.gold_min, t.gold_max, t.loot_id
FROM creature_template t
WHERE t.entry IN ($ids)
  AND t.patch = (SELECT MAX(p.patch) FROM creature_template p WHERE p.entry = t.entry)
ORDER BY t.entry;
"@
    foreach ($t in $templates) {
        $entry, $name, $lmin, $lmax, $class, $d1, $d2, $d3, $d4, $scale, $atk, $hpMul, $dmgMul, $walk, $run, $type, $goldMin, $goldMax, $lootId = $t
        $displays = @($d1, $d2, $d3, $d4) | Where-Object { $_ -ne '0' }
        $stats = Invoke-Query "SELECT level, health, melee_damage, attack_power FROM creature_classlevelstats WHERE class=$class AND level BETWEEN $lmin AND $lmax ORDER BY level;"
        $health = @(); $damage = @()
        foreach ($s in $stats) {
            $health += [math]::Max(1, [math]::Round([double]$s[1] * [double]$hpMul))
            $damage += Format-Num ((([double]$s[2] + [double]$s[3] / 14.0) * [double]$atk / 1000.0) * [double]$dmgMul)
        }
        [void]$out.AppendLine('[[creature]]')
        [void]$out.AppendLine("entry = $entry")
        [void]$out.AppendLine("name = $(Format-Str $name)")
        [void]$out.AppendLine("level_min = $lmin")
        [void]$out.AppendLine("level_max = $lmax")
        [void]$out.AppendLine("displays = [$($displays -join ', ')]")
        [void]$out.AppendLine("scale = $(Format-Num ([math]::Max([double]$scale, 0) ))")
        [void]$out.AppendLine("attack_ms = $atk")
        [void]$out.AppendLine("health = [$($health -join ', ')]")
        [void]$out.AppendLine("damage = [$($damage -join ', ')]")
        [void]$out.AppendLine("speed_walk = $(Format-Num $walk)")
        [void]$out.AppendLine("speed_run = $(Format-Num $run)")
        [void]$out.AppendLine("creature_type = $type")
        # Copper dropped, rolled evenly between the two (vmangos `Loot::generateMoneyLoot`).
        [void]$out.AppendLine("money = [$goldMin, $goldMax]")
        [void]$out.AppendLine()
        if ($lootId -ne '0') { $lootIds[$entry] = $lootId }
    }

    # Loot: each creature's creature_loot_template rows at patch 1.12 (10). Every row rolls on its own;
    # a reference row (negative mincountOrRef) rolls once and then gives one item of its
    # reference_loot_template list, picked evenly, as vmangos does for a group of zero-chance rows.
    # Quest-only rows (negative chance) are left out: Hearthmoor's quests are its own.
    $lootRows = 0
    $lootItems = [Collections.Generic.HashSet[string]]::new()
    foreach ($entry in $lootIds.Keys) {
        $rows = Invoke-Query @"
SELECT l.item, l.ChanceOrQuestChance, l.groupid, l.mincountOrRef, l.maxcount
FROM creature_loot_template l
WHERE l.entry = $($lootIds[$entry]) AND l.condition_id = 0 AND l.patch_min <= 10 AND l.patch_max >= 10
ORDER BY l.item;
"@
        foreach ($r in $rows) {
            $item, $chance, $group, $min, $max = $r
            if ([double]$chance -le 0) { continue }
            if ($group -ne '0') { throw "creature $entry loot $item is in group $group; groups are not exported yet" }
            if ([int]$min -lt 0) {
                $picks = Invoke-Query "SELECT item FROM reference_loot_template WHERE entry = $(-[int]$min) AND condition_id = 0 AND patch_min <= 10 AND patch_max >= 10 ORDER BY item;"
                $pickItems = @($picks | ForEach-Object { $_[0] })
                $lootCount = '[1, 1]'
            } else {
                $pickItems = @($item)
                $lootCount = "[$min, $max]"
            }
            foreach ($i in $pickItems) { [void]$lootItems.Add($i) }
            [void]$loot.AppendLine('[[loot]]')
            [void]$loot.AppendLine("creature = $entry")
            [void]$loot.AppendLine("chance = $(Format-Num $chance)")
            [void]$loot.AppendLine("count = $lootCount")
            [void]$loot.AppendLine("items = [$($pickItems -join ', ')]")
            [void]$loot.AppendLine()
            $lootRows++
        }
    }

    $spawns = Invoke-Query @"
SELECT c.guid, c.id, c.position_x, c.position_y, c.position_z, c.orientation, c.wander_distance,
       c.spawntimesecsmin
FROM creature c
WHERE c.map = $($z.map) AND c.patch_max >= 10 AND c.id IN ($ids)
  AND (c.id IN ($named)
       OR SQRT(POW(c.position_x - ($($z.x)), 2) + POW(c.position_y - ($($z.y)), 2)) < $($z.radius))
ORDER BY c.guid;
"@
    $count = 0
    foreach ($s in $spawns) {
        $guid, $id, $x, $y, $zz, $o, $wander, $respawn = $s
        [void]$out.AppendLine('[[spawn]]')
        [void]$out.AppendLine("id = $guid")
        [void]$out.AppendLine("entry = $id")
        [void]$out.AppendLine("pos = [$(Format-Num $x), $(Format-Num $y), $(Format-Num $zz)]")
        [void]$out.AppendLine("facing = $(Format-Num $o)")
        [void]$out.AppendLine("wander = $(Format-Num $wander)")
        [void]$out.AppendLine("respawn_s = $respawn")
        [void]$out.AppendLine()
        $count++
    }

    # The people: their look, title and spot, and what they hold (creature_equip_template's items, as
    # item_template draws them).
    $npcIds = Join-Ids $z.npcs
    $people = Invoke-Query @"
SELECT c.guid, c.id, t.name, IFNULL(t.subname, ''), t.display_id1, t.display_scale1, c.position_x,
       c.position_y, c.position_z, c.orientation, t.equipment_id
FROM creature c
JOIN creature_template t ON t.entry = c.id
  AND t.patch = (SELECT MAX(p.patch) FROM creature_template p WHERE p.entry = t.entry)
WHERE c.map = $($z.map) AND c.patch_max >= 10 AND c.id IN ($npcIds)
  AND SQRT(POW(c.position_x - ($($z.x)), 2) + POW(c.position_y - ($($z.y)), 2)) < $($z.radius)
ORDER BY c.guid;
"@
    $npcCount = 0
    foreach ($p in $people) {
        $guid, $id, $name, $sub, $display, $scale, $x, $y, $zz, $o, $equip = $p
        $weapons = @()
        if ($equip -ne '0') {
            $items = Invoke-Query "SELECT item1, item2, item3 FROM creature_equip_template WHERE entry = $equip ORDER BY patch_min DESC LIMIT 1;"
            if ($items.Count -gt 0) {
                for ($slot = 0; $slot -lt 3; $slot++) {
                    $item = $items[0][$slot]
                    if ($item -eq '0') { continue }
                    $info = Invoke-Query "SELECT display_id, class, subclass, material, inventory_type, sheath FROM item_template WHERE entry = $item ORDER BY patch DESC LIMIT 1;"
                    if ($info.Count -eq 0) { continue }
                    $weapons += "[$slot, $($info[0] -join ', ')]"
                }
            }
        }
        [void]$out.AppendLine('[[npc]]')
        [void]$out.AppendLine("entry = $id")
        [void]$out.AppendLine("name = $(Format-Str $name)")
        [void]$out.AppendLine("subname = $(Format-Str $sub)")
        [void]$out.AppendLine("display = $display")
        [void]$out.AppendLine("scale = $(Format-Num ([math]::Max([double]$scale, 0)))")
        [void]$out.AppendLine("pos = [$(Format-Num $x), $(Format-Num $y), $(Format-Num $zz)]")
        [void]$out.AppendLine("facing = $(Format-Num $o)")
        [void]$out.AppendLine("weapons = [$($weapons -join ', ')]")
        [void]$out.AppendLine()
        $npcCount++
    }

    # The items, with every field SMSG_ITEM_QUERY_SINGLE_RESPONSE carries that Hearthmoor's items use.
    # Vendor stock, in the vendor's own row order. Limited stock (maxcount) is not exported yet.
    $vendorText = [Text.StringBuilder]::new()
    $vendorItems = @()
    foreach ($v in $z.vendors) {
        $rows = Invoke-Query "SELECT item FROM npc_vendor WHERE entry = $v AND condition_id = 0 ORDER BY slot, item;"
        $stock = @($rows | ForEach-Object { $_[0] })
        foreach ($extra in $z.vendor_extra) {
            if ($extra.npc -ne $v) { continue }
            foreach ($e in $extra.items) { if ("$e" -notin $stock) { $stock += "$e" } }
        }
        # UNIT_NPC_FLAG_REPAIR (0x4000): an armorer or weaponsmith who mends gear.
        $flags = Invoke-Query "SELECT t.npc_flags FROM creature_template t WHERE t.entry = $v ORDER BY t.patch DESC LIMIT 1;"
        $repairs = ([int]$flags[0][0] -band 0x4000) -ne 0
        $vendorItems += $stock
        [void]$vendorText.AppendLine('[[vendor]]')
        [void]$vendorText.AppendLine("npc = $v")
        [void]$vendorText.AppendLine("items = [$($stock -join ', ')]")
        [void]$vendorText.AppendLine("repair = $($repairs.ToString().ToLower())")
        [void]$vendorText.AppendLine()
    }

    foreach ($extra in $z.vendor_extra) {
        if ($extra.npc -notin $z.vendors) { throw "vendor_extra names npc $($extra.npc), which is not in vendors" }
    }

    # Trade items found by name: the product of a spell (the recipe), so a same-named item that no
    # recipe makes is left out. Names with no match are reported, not fatal ("Rough Copper Vest" may
    # not exist in this database).
    $tradeFound = @()
    if ($z.trade_names) {
        $nameList = ($z.trade_names | ForEach-Object { "'" + ($_ -replace "'", "''") + "'" }) -join ','
        $tradeRows = Invoke-Query @"
SELECT i.entry, i.name
FROM item_template i
WHERE i.name IN ($nameList) AND i.class IN (2, 4)
  AND i.patch = (SELECT MAX(p.patch) FROM item_template p WHERE p.entry = i.entry)
  AND EXISTS (SELECT 1 FROM spell_template s
              WHERE s.build = (SELECT MAX(b.build) FROM spell_template b WHERE b.entry = s.entry)
                AND i.entry IN (s.effectItemType1, s.effectItemType2, s.effectItemType3))
ORDER BY i.entry;
"@
        $tradeFound = @($tradeRows | ForEach-Object { $_[0] })
        foreach ($n in $z.trade_names) {
            if (-not (@($tradeRows | Where-Object { $_[1] -eq $n }))) { Write-Warning "trade item '$n' not found" }
        }
    }

    $itemIds = Join-Ids (@($z.items) + @($z.trade_items) + @($tradeFound) + @($lootItems) + @($vendorItems) | Sort-Object -Unique)
    $items = Invoke-Query @"
SELECT i.entry, i.name, i.class, i.subclass, i.display_id, i.quality, i.flags, i.buy_price,
       i.sell_price, i.inventory_type, i.item_level, i.required_level, i.max_count, i.stackable,
       i.armor, i.dmg_min1, i.dmg_max1, i.dmg_type1, i.delay, i.block, i.bonding, i.material,
       i.sheath, i.max_durability, i.container_slots, IFNULL(i.description, ''),
       i.stat_type1, i.stat_value1, i.stat_type2, i.stat_value2, i.stat_type3, i.stat_value3,
       i.buy_count
FROM item_template i
WHERE i.entry IN ($itemIds)
  AND i.patch = (SELECT MAX(p.patch) FROM item_template p WHERE p.entry = i.entry)
ORDER BY i.entry;
"@
    foreach ($i in $items) {
        $f = $i
        $stats = @()
        for ($k = 26; $k -lt 32; $k += 2) { if ($f[$k] -ne '0' -and $f[$k + 1] -ne '0') { $stats += "[$($f[$k]), $($f[$k + 1])]" } }
        [void]$out.AppendLine('[[item]]')
        [void]$out.AppendLine("entry = $($f[0])")
        [void]$out.AppendLine("name = $(Format-Str $f[1])")
        [void]$out.AppendLine("class = $($f[2])")
        [void]$out.AppendLine("subclass = $($f[3])")
        [void]$out.AppendLine("display = $($f[4])")
        [void]$out.AppendLine("quality = $($f[5])")
        [void]$out.AppendLine("flags = $($f[6])")
        [void]$out.AppendLine("buy_price = $($f[7])")
        [void]$out.AppendLine("sell_price = $($f[8])")
        [void]$out.AppendLine("inventory_type = $($f[9])")
        [void]$out.AppendLine("item_level = $($f[10])")
        [void]$out.AppendLine("required_level = $($f[11])")
        [void]$out.AppendLine("max_count = $($f[12])")
        [void]$out.AppendLine("stackable = $($f[13])")
        [void]$out.AppendLine("armor = $($f[14])")
        [void]$out.AppendLine("dmg_min = $(Format-Num $f[15])")
        [void]$out.AppendLine("dmg_max = $(Format-Num $f[16])")
        [void]$out.AppendLine("dmg_type = $($f[17])")
        [void]$out.AppendLine("delay_ms = $($f[18])")
        [void]$out.AppendLine("block = $($f[19])")
        [void]$out.AppendLine("bonding = $($f[20])")
        [void]$out.AppendLine("material = $($f[21])")
        [void]$out.AppendLine("sheath = $($f[22])")
        [void]$out.AppendLine("max_durability = $($f[23])")
        [void]$out.AppendLine("container_slots = $($f[24])")
        [void]$out.AppendLine("description = $(Format-Str $f[25])")
        [void]$out.AppendLine("stats = [$($stats -join ', ')]")
        [void]$out.AppendLine("buy_count = $($f[32])")
        [void]$out.AppendLine()
    }

    foreach ($e in $z.trade_items) {
        if (-not ($items | Where-Object { $_[0] -eq "$e" })) { Write-Warning "trade item $e not found in item_template" }
    }

    # Game objects: the listed entries, plus every spell-focus object (type 8) within the zone radius
    # whose name holds one of focus_names. The patch rules are the creatures': the template at its
    # latest patch, the spawn live at patch 1.12 (10).
    $near = "g.map = $($z.map) AND g.patch_min <= 10 AND g.patch_max >= 10 AND SQRT(POW(g.position_x - ($($z.x)), 2) + POW(g.position_y - ($($z.y)), 2)) < $($z.radius)"
    $goIds = @($z.objects)
    if ($z.focus_names) {
        $like = ($z.focus_names | ForEach-Object { "t.name LIKE '%" + ($_ -replace "'", "''") + "%'" }) -join ' OR '
        $focus = Invoke-Query @"
SELECT DISTINCT t.entry
FROM gameobject_template t
JOIN gameobject g ON g.id = t.entry
WHERE t.type = 8 AND ($like)
  AND t.patch = (SELECT MAX(p.patch) FROM gameobject_template p WHERE p.entry = t.entry)
  AND $near
ORDER BY t.entry;
"@
        $goIds += @($focus | ForEach-Object { $_[0] })
    }
    $goList = ($goIds | Sort-Object -Unique) -join ','
    $goCount = 0; $goSpawnCount = 0
    if ($goList) {
        $objects = Invoke-Query @"
SELECT t.entry, t.type, t.displayId, t.name, t.size, t.data0
FROM gameobject_template t
WHERE t.entry IN ($goList)
  AND t.patch = (SELECT MAX(p.patch) FROM gameobject_template p WHERE p.entry = t.entry)
ORDER BY t.entry;
"@
        foreach ($o in $objects) {
            $entry, $type, $display, $name, $size, $data0 = $o
            [void]$out.AppendLine('[[gameobject]]')
            [void]$out.AppendLine("entry = $entry")
            [void]$out.AppendLine("type = $type")
            [void]$out.AppendLine("display = $display")
            [void]$out.AppendLine("name = $(Format-Str $name)")
            [void]$out.AppendLine("size = $(Format-Num $size)")
            [void]$out.AppendLine("data0 = $data0")
            [void]$out.AppendLine()
            $goCount++
        }
        foreach ($e in $z.objects) {
            if (-not ($objects | Where-Object { $_[0] -eq "$e" })) { Write-Warning "game object $e not found in gameobject_template" }
        }
        $goSpawns = Invoke-Query @"
SELECT g.guid, g.id, g.position_x, g.position_y, g.position_z, g.orientation, g.rotation0,
       g.rotation1, g.rotation2, g.rotation3, g.spawntimesecsmin
FROM gameobject g
WHERE g.id IN ($goList) AND $near
ORDER BY g.guid;
"@
        foreach ($s in $goSpawns) {
            $guid, $id, $x, $y, $zz, $o, $r0, $r1, $r2, $r3, $respawn = $s
            [void]$out.AppendLine('[[go_spawn]]')
            [void]$out.AppendLine("id = $guid")
            [void]$out.AppendLine("entry = $id")
            [void]$out.AppendLine("pos = [$(Format-Num $x), $(Format-Num $y), $(Format-Num $zz)]")
            [void]$out.AppendLine("facing = $(Format-Num $o)")
            [void]$out.AppendLine("rotation = [$(Format-Num $r0), $(Format-Num $r1), $(Format-Num $r2), $(Format-Num $r3)]")
            [void]$out.AppendLine("respawn_s = $respawn")
            [void]$out.AppendLine()
            $goSpawnCount++
        }
    }

    [void]$out.Append($loot.ToString())
    [void]$out.Append($vendorText.ToString())

    $root = Split-Path -Parent $PSScriptRoot
    $dir = Join-Path $root 'hearthmoor-data'
    New-Item -ItemType Directory -Force $dir | Out-Null
    $file = Join-Path $dir "$ZoneKey.toml"
    [IO.File]::WriteAllText($file, $out.ToString(), [Text.UTF8Encoding]::new($false))
    "wrote $file : $($templates.Count) creature types, $count spawns, $npcCount people, $($items.Count) items, $lootRows loot rows, $($z.vendors.Count) vendors, $goCount game objects, $goSpawnCount object spawns"
}

if ($Discover) {
    if (-not $zones.ContainsKey($Discover)) { throw "unknown zone '$Discover' (known: $((@($zones.Keys) | Sort-Object) -join ', '))" }
    Show-Discovery $Discover $zones[$Discover]
    return
}

$known = @($zones.Keys | Sort-Object)
if ($Zone -eq 'all') {
    $todo = $known
} elseif ($zones.ContainsKey($Zone)) {
    $todo = @($Zone)
} else {
    throw "unknown zone '$Zone' (known: all, $($known -join ', '))"
}
foreach ($key in $todo) { Export-Zone $key $zones[$key] }
