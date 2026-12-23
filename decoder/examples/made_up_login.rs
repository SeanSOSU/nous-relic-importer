//! A made-up account logging in, as the PearlSR emulator's server sends it over plain TCP. The decoder's and the live
//! importer's tests read it, so the repo needs no recorded login: a recording holds somebody's account and is never
//! committed. As a program it writes the same capture to a file, for the site's tests and tools/linux-e2e.sh:
//!
//!   cargo run -p sync-decoder --example made_up_login -- made-up-login.pcap
//!
//! Its messages are written with reliquary's own definitions, so it always speaks the protocol this build reads. That
//! the game speaks it too, only a recorded login shows (decoder/src/lib.rs, NRI_LOGIN_PCAP).

use protobuf::Message;
use reliquary::network::command::command_id;
use reliquary::network::command::proto::Avatar::Avatar;
use reliquary::network::command::proto::AvatarPathData::AvatarPathData;
use reliquary::network::command::proto::Equipment::Equipment;
use reliquary::network::command::proto::GetAvatarDataScRsp::GetAvatarDataScRsp;
use reliquary::network::command::proto::GetBagScRsp::GetBagScRsp;
use reliquary::network::command::proto::PlayerGetTokenScRsp::PlayerGetTokenScRsp;
use reliquary::network::command::proto::Relic::Relic;
use reliquary::network::command::proto::RelicAffix::RelicAffix;
use sync_core::frames::{HEAD_MAGIC, TAIL_MAGIC};
use sync_core::packets::{EMULATOR_PORT, ethernet_frame};

/// Each character and the light cone they wear: the male Trailblazer (Destruction), March 7th, Ellen, Astra Yao.
pub const CHARACTERS: [(u32, u32); 4] = [(8001, 20000), (1001, 20003), (1514, 23066), (1515, 23067)];
/// The six relics each character wears: head, hands, body and feet of set 101, sphere and rope of set 301.
const RELICS: [u32; 6] = [61011, 61012, 61013, 61014, 63015, 63016];
pub const RELIC_COUNT: usize = CHARACTERS.len() * RELICS.len();

/// Small enough that messages arrive in pieces, as a real account's do.
const SEGMENT: usize = 200;

/// `message` as the game's server frames it.
fn frame(id: u16, message: &impl Message) -> Vec<u8> {
    let body = message.write_to_bytes().unwrap();
    let mut frame = HEAD_MAGIC.to_vec();
    frame.extend(id.to_be_bytes());
    frame.extend(0u16.to_be_bytes());
    frame.extend((body.len() as u32).to_be_bytes());
    frame.extend(body);
    frame.extend(TAIL_MAGIC);
    frame
}

/// One TCP segment from the server to the game, both on this computer, as an Ethernet frame.
fn segment(seq: u32, flags: u8, payload: &[u8]) -> Vec<u8> {
    let mut ip = vec![0x45, 0, 0, 0, 0, 0, 0, 0, 64, 6, 0, 0, 127, 0, 0, 1, 127, 0, 0, 1];
    ip[2..4].copy_from_slice(&((40 + payload.len()) as u16).to_be_bytes());
    ip.extend(EMULATOR_PORT.to_be_bytes());
    ip.extend(50000u16.to_be_bytes());
    ip.extend(seq.to_be_bytes());
    ip.extend([0, 0, 0, 0, 0x50, flags, 0xff, 0xff, 0, 0, 0, 0]);
    ip.extend(payload);
    ethernet_frame(0x0800, &ip)
}

/// The login as a little-endian microsecond pcap of Ethernet frames, the server's side only.
pub fn pcap() -> Vec<u8> {
    let token = PlayerGetTokenScRsp { uid: 1, ..Default::default() };
    let (mut bag, mut avatars) = (GetBagScRsp::new(), GetAvatarDataScRsp::new());
    for (wearer, light_cone) in CHARACTERS {
        avatars.avatar_list.push(Avatar { base_avatar_id: wearer, level: 80, promotion: 6, ..Default::default() });
        avatars.avatar_path_data_info_list.push(AvatarPathData { avatar_id: wearer, rank: 6, ..Default::default() });
        bag.equipment_list.push(Equipment {
            unique_id: 1 + bag.equipment_list.len() as u32,
            tid: light_cone,
            level: 80,
            promotion: 6,
            rank: 1,
            equip_avatar_id: wearer,
            ..Default::default()
        });
        for tid in RELICS {
            bag.relic_list.push(Relic {
                unique_id: 1001 + bag.relic_list.len() as u32,
                tid,
                level: 12,
                main_affix_id: 1,
                sub_affix_list: (7..=10).map(|affix_id| RelicAffix { affix_id, cnt: 1, step: 1, ..Default::default() }).collect(),
                equip_avatar_id: wearer,
                ..Default::default()
            });
        }
    }
    let stream = [
        frame(command_id::PlayerGetTokenScRsp, &token),
        frame(command_id::GetBagScRsp, &bag),
        frame(command_id::GetAvatarDataScRsp, &avatars),
    ]
    .concat();

    const FIRST: u32 = 1000;
    let mut segments = vec![segment(FIRST, 0x12, &[])];
    segments.extend(stream.chunks(SEGMENT).enumerate().map(|(i, part)| segment(FIRST + 1 + (i * SEGMENT) as u32, 0x18, part)));

    let mut pcap = 0xa1b2_c3d4u32.to_le_bytes().to_vec();
    pcap.extend([2, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 0, 0, 1, 0, 0, 0]);
    for (at, segment) in segments.iter().enumerate() {
        for field in [at as u32, 0, segment.len() as u32, segment.len() as u32] {
            pcap.extend(field.to_le_bytes());
        }
        pcap.extend(segment);
    }
    pcap
}

#[allow(dead_code)] // The tests take `pcap` alone.
fn main() {
    let path = std::env::args().nth(1).expect("the file to write");
    std::fs::write(&path, pcap()).unwrap();
    println!("{path}: a made-up login with {} characters and {RELIC_COUNT} relics", CHARACTERS.len());
}
