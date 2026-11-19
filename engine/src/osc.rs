//! OSC over UDP: a receiver thread that flattens bundles and forwards numeric messages.

use std::net::UdpSocket;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use rosc::{OscPacket, OscType};

use crate::types::OscMsg;

#[derive(Default)]
pub struct OscStats {
    pub count: AtomicU64,
    pub last_addr: Mutex<String>,
}

/// Binds 0.0.0.0:`port` (so other machines on the network can send too) and forwards every
/// message to `tx`.
pub fn spawn(port: u16, tx: Sender<OscMsg>, stats: Arc<OscStats>) -> std::io::Result<()> {
    let socket = UdpSocket::bind(("0.0.0.0", port))?;
    std::thread::Builder::new().name("osc".into()).spawn(move || {
        let mut buf = [0u8; rosc::decoder::MTU];
        loop {
            let Ok((n, _from)) = socket.recv_from(&mut buf) else { continue };
            let Ok((_, packet)) = rosc::decoder::decode_udp(&buf[..n]) else { continue };
            let mut msgs = Vec::new();
            flatten(packet, &mut msgs);
            for m in msgs {
                stats.count.fetch_add(1, Ordering::Relaxed);
                *stats.last_addr.lock().unwrap() = m.addr.clone();
                if tx.send(m).is_err() {
                    return;
                }
            }
        }
    })?;
    Ok(())
}

fn flatten(packet: OscPacket, out: &mut Vec<OscMsg>) {
    match packet {
        OscPacket::Message(m) => {
            let args = m
                .args
                .iter()
                .filter_map(|a| match a {
                    OscType::Float(f) => Some(*f),
                    OscType::Double(d) => Some(*d as f32),
                    OscType::Int(i) => Some(*i as f32),
                    OscType::Long(l) => Some(*l as f32),
                    OscType::Bool(b) => Some(*b as u8 as f32),
                    _ => None,
                })
                .collect();
            out.push(OscMsg { addr: m.addr, args });
        }
        OscPacket::Bundle(b) => b.content.into_iter().for_each(|p| flatten(p, out)),
    }
}
