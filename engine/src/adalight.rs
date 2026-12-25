//! Adalight frame: "Ada", LED count - 1 (big endian), checksum, then colour bytes.
use crate::config::{Order, Rgb};

/// LEDs beyond `leds` up to `total` are sent black.
pub fn encode(leds: &[Rgb], total: u16, order: Order, out: &mut Vec<u8>) {
    let [hi, lo] = total.saturating_sub(1).to_be_bytes();
    let [a, b, c] = match order {
        Order::Rgb => [0, 1, 2],
        Order::Rbg => [0, 2, 1],
        Order::Grb => [1, 0, 2],
        Order::Gbr => [1, 2, 0],
        Order::Brg => [2, 0, 1],
        Order::Bgr => [2, 1, 0],
    };
    out.clear();
    out.extend([b'A', b'd', b'a', hi, lo, hi ^ lo ^ 0x55]);
    for i in 0..total as usize {
        let p = leds.get(i).copied().unwrap_or_default();
        out.extend([p[a], p[b], p[c]]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_150() {
        let mut f = vec![];
        encode(&[[1, 2, 3]; 114], 150, Order::Rgb, &mut f);
        assert_eq!(f.len(), 456);
        assert_eq!(f[..6], [0x41, 0x64, 0x61, 0x00, 0x95, 0xC0]);
        assert_eq!(f[6..9], [1, 2, 3]);
        assert!(f[6 + 342..].iter().all(|&b| b == 0));
        encode(&[[1, 2, 3]], 1, Order::Grb, &mut f);
        assert_eq!(f[6..], [2, 1, 3]);
    }
}
