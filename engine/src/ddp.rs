//! DDP (Distributed Display Protocol) packets, the realtime format WLED listens for on UDP 4048.
//!
//! Header (10 bytes): flags (0x40 = v1, | 0x01 = push on the last packet), sequence (1-15),
//! data type (0x0B = RGB, 8 bit), destination id (1 = default output), byte offset (u32 BE),
//! payload length (u16 BE). WLED shows the frame when the packet with the push flag arrives.

pub const PORT: u16 = 4048;
/// 480 RGB pixels per packet, the size WLED and most senders use.
const MAX_PAYLOAD: usize = 1440;

pub fn packets(rgb: &[u8], sequence: u8) -> Vec<Vec<u8>> {
    let seq = (sequence % 15) + 1;
    let chunks: Vec<&[u8]> = if rgb.is_empty() { vec![&[][..]] } else { rgb.chunks(MAX_PAYLOAD).collect() };
    let n = chunks.len();
    chunks
        .into_iter()
        .enumerate()
        .map(|(i, chunk)| {
            let offset = (i * MAX_PAYLOAD) as u32;
            let mut p = Vec::with_capacity(10 + chunk.len());
            p.push(if i == n - 1 { 0x41 } else { 0x40 });
            p.push(seq);
            p.push(0x0B);
            p.push(0x01);
            p.extend_from_slice(&offset.to_be_bytes());
            p.extend_from_slice(&(chunk.len() as u16).to_be_bytes());
            p.extend_from_slice(chunk);
            p
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_packet_has_push_and_header() {
        let data = vec![7u8; 900];
        let ps = packets(&data, 0);
        assert_eq!(ps.len(), 1);
        let p = &ps[0];
        assert_eq!(&p[..10], &[0x41, 1, 0x0B, 1, 0, 0, 0, 0, 0x03, 0x84]);
        assert_eq!(p.len(), 910);
    }

    #[test]
    fn large_frames_are_split_with_offsets() {
        let data = vec![1u8; 1440 + 30];
        let ps = packets(&data, 3);
        assert_eq!(ps.len(), 2);
        assert_eq!(ps[0][0], 0x40);
        assert_eq!(ps[1][0], 0x41);
        assert_eq!(&ps[1][4..8], &1440u32.to_be_bytes());
        assert_eq!(&ps[1][8..10], &30u16.to_be_bytes());
    }
}
