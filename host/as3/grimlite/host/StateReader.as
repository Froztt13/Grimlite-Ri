package grimlite.host {
    import grimoire.game.Player;

    /**
     * Extracts normalized player and combat state snapshots from AQW's `game` object.
     */
    public class StateReader {
        private static const PLAYER_STATE_KEYS:Array = [
                "loggedIn", "username",
                "hp", "maxHp", "mp", "maxMp",
                "level", "gold",
                "map", "cell", "pad",
                "state", "alive",
                "targetName", "targetHp", "targetMaxHp"
            ];

        public static function readPlayerState(game:*):Object {
            var out:Object = {
                    loggedIn: false,
                    username: "",
                    hp: 0,
                    maxHp: 0,
                    mp: 0,
                    maxMp: 0,
                    level: 0,
                    gold: 0,
                    map: "",
                    cell: "",
                    pad: "",
                    state: 0,
                    alive: false,
                    targetName: "",
                    targetHp: 0,
                    targetMaxHp: 0
                };
            try {
                if (game != null && game.sfc != null && game.sfc.isConnected && game.world != null && game.world.myAvatar != null) {
                    var av:* = game.world.myAvatar;
                    var data:* = av.objData;
                    var leaf:* = av.dataLeaf;
                    out.loggedIn = true;
                    if (data != null) {
                        out.username = String(data.strUsername || "");
                        out.level = int(data.intLevel);
                        out.gold = int(data.intGold);
                    }
                    if (leaf != null) {
                        out.hp = int(leaf.intHP);
                        out.maxHp = int(leaf.intHPMax);
                        out.mp = int(leaf.intMP);
                        out.maxMp = int(leaf.intMPMax);
                        out.state = int(leaf.intState);
                        out.alive = out.hp > 0 && out.state > 0;
                    }
                    else if (data != null) {
                        out.hp = int(data.intHP);
                        out.maxHp = int(data.intHPMax);
                        out.mp = int(data.intMP);
                        out.maxMp = int(data.intMPMax);
                        out.state = int(data.intState);
                        out.alive = out.maxHp == 0 || (out.hp > 0 && out.state > 0);
                    }
                    out.map = String(game.world.strMapName || "");
                    out.cell = String(game.world.strFrame || "");
                    out.pad = String(game.world.strPad || "");
                    if (av.target != null) {
                        if (av.target.objData != null) {
                            out.targetName = String(av.target.objData.strMonName || av.target.objData.strUsername || "");
                        }
                        var tLeaf:* = av.target.dataLeaf != null ? av.target.dataLeaf : av.target.objData;
                        if (tLeaf != null) {
                            out.targetHp = int(tLeaf.intHP);
                            out.targetMaxHp = int(tLeaf.intHPMax);
                        }
                    }
                }
            }
            catch (e:Error) {
            }
            return out;
        }

        public static function samePlayerState(a:Object, b:Object):Boolean {
            if (a == null || b == null) {
                return false;
            }
            for each (var key:String in PLAYER_STATE_KEYS) {
                if (a[key] !== b[key]) {
                    return false;
                }
            }
            return true;
        }

        public static function readCombatState(game:*):Object {
            var out:Object = {
                    className: "",
                    hp: 0,
                    maxHp: 1,
                    mp: 0,
                    hasTarget: false,
                    counterAttack: false,
                    ready: [false, false, false, false, false, false],
                    selfAuras: {},
                    targetAuras: {}
                };
            try {
                if (game != null && game.world != null && game.world.myAvatar != null) {
                    var av:* = game.world.myAvatar;
                    var data:* = av.objData;
                    var leaf:* = av.dataLeaf;
                    if (data != null && data.strClassName != null) {
                        out.className = String(data.strClassName);
                    }
                    if (leaf != null) {
                        out.hp = int(leaf.intHP);
                        out.maxHp = int(leaf.intHPMax) > 0 ? int(leaf.intHPMax) : 1;
                        out.mp = int(leaf.intMP);
                        out.selfAuras = collectAuras(leaf.auras);
                    }
                    else if (data != null) {
                        out.hp = int(data.intHP);
                        out.maxHp = int(data.intHPMax) > 0 ? int(data.intHPMax) : 1;
                        out.mp = int(data.intMP);
                    }
                    var hasTgt:Boolean = av.target != null && av.target.dataLeaf != null && int(av.target.dataLeaf.intHP) > 0;
                    out.hasTarget = hasTgt;
                    if (hasTgt) {
                        var tAuras:* = av.target.dataLeaf.auras;
                        out.targetAuras = collectAuras(tAuras);
                        if (tAuras != null) {
                            for each (var ta:Object in tAuras) {
                                if (ta != null && ta.nam != null && String(ta.nam).toLowerCase().indexOf("counter attack") > -1) {
                                    out.counterAttack = true;
                                    break;
                                }
                            }
                        }
                    }
                    var cmc:Number = 1.0;
                    if (leaf != null && leaf.sta != null && leaf.sta.$cmc != null) {
                        var parsedCmc:Number = Number(leaf.sta.$cmc);
                        if (!isNaN(parsedCmc)) {
                            cmc = parsedCmc < 0 ? 0 : parsedCmc;
                        }
                    }
                    var active:Array = (game.world.actions != null) ? (game.world.actions.active as Array) : null;
                    if (active != null) {
                        for (var i:int = 0; i < 6; i++) {
                            var sk:Object = active[i];
                            if (sk == null) {
                                continue;
                            }
                            var baseMp:Number = Number(sk.mp || 0);
                            var reqMp:int = baseMp > 0 ? int(Math.round(baseMp * cmc)) : 0;
                            var enoughMp:Boolean = reqMp <= 0 || out.mp >= reqMp;
                            if (sk.isOK && !sk.skillLock && enoughMp && Player.SkillAvailable(String(i)) == 0) {
                                out.ready[i] = true;
                            }
                        }
                    }
                }
            }
            catch (e:Error) {
            }
            return out;
        }

        private static function collectAuras(raw:*):Object {
            var map:Object = {};
            if (raw == null) {
                return map;
            }
            for each (var aura:Object in raw) {
                if (aura != null && aura.nam != null) {
                    var key:String = String(aura.nam).toLowerCase().replace(/[\s\-_]/g, "");
                    if (key.length > 0) {
                        var n:Number = parseFloat(aura.val);
                        var v:int = (!isNaN(n) && n > 0) ? int(Math.ceil(n)) : 1;
                        if (map[key] == null || v > int(map[key])) {
                            map[key] = v;
                        }
                    }
                }
            }
            return map;
        }
    }
}
