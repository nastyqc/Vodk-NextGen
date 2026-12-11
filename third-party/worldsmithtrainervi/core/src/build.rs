// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.

pub struct Offsets {
    pub local_player: u64,
    pub ped_pool: u64,
    pub entity_pools: u64,
    pub camera: u64,
    pub render_size: u64,
    pub item_db: u64,
    pub item_def: u64,
    pub weapon_model_vt: u64,
    pub body_node_eval: u64,
}

pub struct Build {
    pub name: &'static str,
    pub codeview_guid: [u8; 16],
    pub codeview_age: u32,
    pub size_of_image: u32,
    pub offsets: Offsets,
}

pub const BUILDS: &[Build] = &[Build {
    name: crate::gd::BUILD,
    codeview_guid: crate::gd::CODEVIEW_GUID,
    codeview_age: crate::gd::CODEVIEW_AGE as u32,
    size_of_image: crate::gd::SIZE_OF_IMAGE as u32,
    offsets: Offsets { local_player: crate::gd::LOCAL_PLAYER, ped_pool: crate::gd::PED_POOL, entity_pools: crate::gd::ENTITY_TYPE_POOLS, camera: crate::gd::CAMERA, render_size: crate::gd::RENDER_SIZE, item_db: crate::gd::ITEM_DB, item_def: crate::gd::ITEM_DEF, weapon_model_vt: crate::gd::WEAPON_MODEL_VTABLE, body_node_eval: crate::gd::BODY_NODE_EVAL },
}];
