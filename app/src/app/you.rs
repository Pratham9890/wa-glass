//! How long messages stay in new chats, in seconds.

pub const STAY: [(u32, &str); 4] = [(0, "Off"), (86_400, "24 hours"), (604_800, "7 days"), (7_776_000, "90 days")];
