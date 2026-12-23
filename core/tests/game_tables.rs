//! The game tables core/build.rs compiles in must name everything a player can own: the exporter leaves out any
//! character or light cone they do not name, without an error. Every game patch adds its own to PATCH_CHARACTERS
//! and PATCH_LIGHT_CONES (README.md, "Every game patch", step 4).

use std::collections::BTreeSet;

use protobuf::Message;
use reliquary::network::command::proto::Avatar::Avatar;
use reliquary::network::command::proto::AvatarPathData::AvatarPathData;
use reliquary::network::command::proto::Equipment::Equipment;
use reliquary::network::command::proto::GetAvatarDataScRsp::GetAvatarDataScRsp;
use reliquary::network::command::proto::GetBagScRsp::GetBagScRsp;
use reliquary::network::command::proto::PlayerGetTokenScRsp::PlayerGetTokenScRsp;
use reliquary::network::command::proto::Relic::Relic;
use reliquary::network::command::{GameCommand, command_id};
use sync_core::export::Exporter;
use sync_core::export::database::get_database;
use sync_core::export::fribbels::OptimizerExporter;
use sync_core::frames::{HEAD_MAGIC, TAIL_MAGIC};

/// The newest patch's characters (4.8): game id, name, path.
const PATCH_CHARACTERS: [(u32, &str, &str); 2] = [(1514, "Ellen", "Destruction"), (1515, "Astra Yao", "Harmony")];
/// The newest patch's light cones (4.8): game id, name.
const PATCH_LIGHT_CONES: [(u32, &str); 2] = [(23066, "No Shifts on Rainy Days"), (23067, "Shine Bright Like Her")];

const TRAILBLAZER: u32 = 8001;

/// `message` as the game's server sends it.
fn command(id: u16, message: &impl Message) -> GameCommand {
    let body = message.write_to_bytes().unwrap();
    let mut frame = HEAD_MAGIC.to_vec();
    frame.extend(id.to_be_bytes());
    frame.extend(0u16.to_be_bytes());
    frame.extend((body.len() as u32).to_be_bytes());
    frame.extend(body);
    frame.extend(TAIL_MAGIC);
    GameCommand::try_new(frame).unwrap()
}

#[test]
fn a_login_with_the_newest_patchs_characters_and_light_cones_brings_them_all_in() {
    let mut token = PlayerGetTokenScRsp::new();
    token.uid = 1;

    // Each new character at level 80, each new light cone worn by one of them, and one old relic.
    let mut avatars = GetAvatarDataScRsp::new();
    for id in PATCH_CHARACTERS.map(|(id, ..)| id).into_iter().chain([TRAILBLAZER]) {
        avatars.avatar_list.push(Avatar { base_avatar_id: id, level: 80, promotion: 6, ..Default::default() });
        avatars.avatar_path_data_info_list.push(AvatarPathData { avatar_id: id, rank: 2, ..Default::default() });
    }
    let mut bag = GetBagScRsp::new();
    for (i, (tid, _)) in PATCH_LIGHT_CONES.into_iter().enumerate() {
        let (wearer, ..) = PATCH_CHARACTERS[i % PATCH_CHARACTERS.len()];
        bag.equipment_list.push(Equipment { unique_id: 1 + i as u32, tid, level: 80, rank: 1, equip_avatar_id: wearer, ..Default::default() });
    }
    bag.relic_list.push(Relic { unique_id: 1, tid: 61011, main_affix_id: 1, ..Default::default() });

    let mut exporter = OptimizerExporter::new();
    exporter.read_command(command(command_id::PlayerGetTokenScRsp, &token));
    exporter.read_command(command(command_id::GetBagScRsp, &bag));
    exporter.read_command(command(command_id::GetAvatarDataScRsp, &avatars));
    assert!(exporter.is_initialized(), "the login is not a whole account");
    let export = serde_json::to_value(exporter.export().unwrap()).unwrap();

    let characters = export["characters"].as_array().unwrap();
    for (id, name, path) in PATCH_CHARACTERS {
        let character = characters.iter().find(|c| c["id"] == id.to_string()).unwrap_or_else(|| panic!("{name} ({id}) is left out"));
        assert_eq!(character["name"], name);
        assert_eq!(character["path"], path, "{name}");
        assert_eq!(character["level"], 80, "{name}");
        assert_eq!(character["eidolon"], 2, "{name}");
    }
    let cones = export["light_cones"].as_array().unwrap();
    for (i, (id, name)) in PATCH_LIGHT_CONES.into_iter().enumerate() {
        let cone = cones.iter().find(|c| c["id"] == id.to_string()).unwrap_or_else(|| panic!("{name} ({id}) is left out"));
        assert_eq!(cone["name"], name);
        assert_eq!(cone["location"], PATCH_CHARACTERS[i % PATCH_CHARACTERS.len()].0.to_string(), "{name}");
    }
}

/// The game's data is published in pieces, and new rows can be missing from some tables: 4.8's first commit named
/// 1514 and 1515 but had no skill tree for them. Then core/gamedata.rev needs a later commit.
#[test]
fn every_character_is_in_each_table_and_everything_has_a_name() {
    let db = get_database();
    let named: BTreeSet<u32> = db.avatar_config.0.iter().map(|c| c.AvatarID).collect();
    let with_skill_tree: BTreeSet<u32> = db.avatar_skill_tree_config.0.iter().map(|p| p.AvatarID).collect();
    assert_eq!(named, with_skill_tree, "AvatarConfig and AvatarSkillTreeConfig have different characters");

    let nameless = |name: Option<&str>| name.is_none_or(str::is_empty);
    let characters: Vec<u32> =
        db.avatar_config.0.iter().filter(|c| nameless(c.AvatarName.lookup(&db.text_map))).map(|c| c.AvatarID).collect();
    let cones: Vec<u32> =
        db.equipment_config.0.iter().filter(|c| nameless(c.EquipmentName.lookup(&db.text_map))).map(|c| c.EquipmentID).collect();
    let sets: Vec<u32> = db.relic_set_config.0.iter().filter(|s| nameless(s.SetName.lookup(&db.text_map))).map(|s| s.SetID).collect();
    assert!(
        characters.is_empty() && cones.is_empty() && sets.is_empty(),
        "no name for characters {characters:?}, light cones {cones:?}, relic sets {sets:?}"
    );
}
