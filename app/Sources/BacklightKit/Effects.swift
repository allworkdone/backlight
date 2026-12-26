/// Every effect the engine can play. Names match `EffectKind` in `engine/src/config.rs`.
public enum EffectKind: String, Codable, CaseIterable, Sendable {
    case rainbowSwirl, rainbowSwirlFast, rainbowMood, doubleSwirl, atomicSwirl, waves, seaWaves, plasma
    case warmBlobs, coldBlobs, fullColorBlobs, blueBlobs, greenBlobs, redBlobs, candle, fire, lights, random
    case breath, cinemaBrighten, cinemaDim
    case knightRider, snake, trails, trailsColor, matrix, traces, sparks, collision, pacMan, juggler, xMas
    case policeSolid, policeSingle, strobeRed, strobeWhite, notifyBlue
    case lightClock, flags, shutdown, ledTest, ledTestSequence

    public enum Group: String, CaseIterable, Sendable {
        case rainbow = "Rainbow and Waves"
        case mood = "Mood"
        case moving = "Moving"
        case flashing = "Flashing"
        case other = "Clock, Flags and Tests"
    }

    public var group: Group {
        switch self {
        case .rainbowSwirl, .rainbowSwirlFast, .rainbowMood, .doubleSwirl, .atomicSwirl, .waves, .seaWaves, .plasma: .rainbow
        case .warmBlobs, .coldBlobs, .fullColorBlobs, .blueBlobs, .greenBlobs, .redBlobs, .candle, .fire, .lights,
            .random, .breath, .cinemaBrighten, .cinemaDim: .mood
        case .knightRider, .snake, .trails, .trailsColor, .matrix, .traces, .sparks, .collision, .pacMan, .juggler, .xMas: .moving
        case .policeSolid, .policeSingle, .strobeRed, .strobeWhite, .notifyBlue: .flashing
        case .lightClock, .flags, .shutdown, .ledTest, .ledTestSequence: .other
        }
    }

    public var title: String {
        switch self {
        case .rainbowSwirl: "Rainbow Swirl"
        case .rainbowSwirlFast: "Rainbow Swirl Fast"
        case .rainbowMood: "Rainbow Mood"
        case .doubleSwirl: "Double Swirl"
        case .atomicSwirl: "Atomic Swirl"
        case .waves: "Waves with Colour"
        case .seaWaves: "Sea Waves"
        case .plasma: "Plasma"
        case .warmBlobs: "Warm Mood Blobs"
        case .coldBlobs: "Cold Mood Blobs"
        case .fullColorBlobs: "Full Colour Mood Blobs"
        case .blueBlobs: "Blue Mood Blobs"
        case .greenBlobs: "Green Mood Blobs"
        case .redBlobs: "Red Mood Blobs"
        case .candle: "Candle"
        case .fire: "Fire"
        case .lights: "Lights"
        case .random: "Random"
        case .breath: "Breath"
        case .cinemaBrighten: "Cinema Brighten Lights"
        case .cinemaDim: "Cinema Dim Lights"
        case .knightRider: "Knight Rider"
        case .snake: "Snake"
        case .trails: "Trails"
        case .trailsColor: "Trails Colour"
        case .matrix: "Matrix"
        case .traces: "Colour Traces"
        case .sparks: "Sparks"
        case .collision: "Collision"
        case .pacMan: "Pac-Man"
        case .juggler: "Juggler"
        case .xMas: "X-Mas"
        case .policeSolid: "Police Lights Solid"
        case .policeSingle: "Police Lights Single"
        case .strobeRed: "Strobe Red"
        case .strobeWhite: "Strobe White"
        case .notifyBlue: "Notify Blue"
        case .lightClock: "Light Clock"
        case .flags: "Flags Germany and Sweden"
        case .shutdown: "System Shutdown"
        case .ledTest: "LED Test"
        case .ledTestSequence: "LED Test Sequence"
        }
    }

    /// The colour the effect uses unless another is chosen. `nil` if it has no single colour.
    public var defaultColor: RGB? {
        switch self {
        case .candle: RGB(255, 138, 0)
        case .atomicSwirl: RGB(255, 255, 0)
        case .breath, .sparks, .trails: RGB(255, 255, 255)
        case .knightRider, .snake, .strobeRed, .shutdown: RGB(255, 0, 0)
        default: nil
        }
    }
}
