//! Names of the engine's effects, in the order they are offered.
use backlight_engine::config::EffectKind::{self, *};
use backlight_engine::config::Rgb;

pub const LIST: [(EffectKind, &str); 42] = [
    (RainbowSwirl, "Rainbow Swirl"),
    (RainbowSwirlFast, "Rainbow Swirl Fast"),
    (RainbowMood, "Rainbow Mood"),
    (DoubleSwirl, "Double Swirl"),
    (AtomicSwirl, "Atomic Swirl"),
    (Waves, "Waves with Colour"),
    (SeaWaves, "Sea Waves"),
    (Plasma, "Plasma"),
    (WarmBlobs, "Warm Mood Blobs"),
    (ColdBlobs, "Cold Mood Blobs"),
    (FullColorBlobs, "Full Colour Mood Blobs"),
    (BlueBlobs, "Blue Mood Blobs"),
    (GreenBlobs, "Green Mood Blobs"),
    (RedBlobs, "Red Mood Blobs"),
    (Candle, "Candle"),
    (Fire, "Fire"),
    (Lights, "Lights"),
    (Random, "Random"),
    (Breath, "Breath"),
    (CinemaBrighten, "Cinema Brighten Lights"),
    (CinemaDim, "Cinema Dim Lights"),
    (KnightRider, "Knight Rider"),
    (Snake, "Snake"),
    (Trails, "Trails"),
    (TrailsColor, "Trails Colour"),
    (Matrix, "Matrix"),
    (Traces, "Colour Traces"),
    (Sparks, "Sparks"),
    (Collision, "Collision"),
    (PacMan, "Pac-Man"),
    (Juggler, "Juggler"),
    (XMas, "X-Mas"),
    (PoliceSolid, "Police Lights Solid"),
    (PoliceSingle, "Police Lights Single"),
    (StrobeRed, "Strobe Red"),
    (StrobeWhite, "Strobe White"),
    (NotifyBlue, "Notify Blue"),
    (LightClock, "Light Clock"),
    (Flags, "Flags Germany and Sweden"),
    (Shutdown, "System Shutdown"),
    (LedTest, "LED Test"),
    (LedTestSequence, "LED Test Sequence"),
];

pub fn flashes(k: EffectKind) -> bool {
    matches!(k, PoliceSolid | PoliceSingle | StrobeRed | StrobeWhite | NotifyBlue)
}

/// The colour an effect uses unless another is chosen. Nothing if it has no single colour.
pub fn default_color(k: EffectKind) -> Option<Rgb> {
    match k {
        Candle => Some([255, 138, 0]),
        AtomicSwirl => Some([255, 255, 0]),
        Breath | Sparks | Trails => Some([255; 3]),
        KnightRider | Snake | StrobeRed | Shutdown => Some([255, 0, 0]),
        _ => None,
    }
}

#[test]
fn every_effect_is_offered() {
    assert!(EffectKind::ALL.iter().all(|k| LIST.iter().any(|e| e.0 == *k)));
    assert_eq!(LIST.len(), EffectKind::ALL.len());
}
