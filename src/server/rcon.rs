use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

const SERVERDATA_AUTH: i32 = 3;
const SERVERDATA_EXECCOMMAND: i32 = 2;

/// Minimal zero-dependency Minecraft RCON client for sending commands to an externally running server.
pub fn send_rcon_command(host: &str, port: u16, password: &str, command: &str) -> Result<String, String> {
    let addr_str = format!("{host}:{port}");
    let addr: SocketAddr = addr_str
        .parse()
        .map_err(|e| format!("Invalid RCON address {addr_str}: {e}"))?;

    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))
        .map_err(|e| format!("RCON connect failed ({addr_str}): {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));

    // Authenticate
    write_packet(&mut stream, 1, SERVERDATA_AUTH, password)?;
    let (auth_id, _) = read_packet(&mut stream)?;
    if auth_id == -1 {
        return Err("RCON authentication failed (wrong rcon.password)".into());
    }

    // Execute command
    let clean = command.trim().trim_start_matches('/');
    write_packet(&mut stream, 2, SERVERDATA_EXECCOMMAND, clean)?;
    let (_, body) = read_packet(&mut stream)?;
    Ok(body)
}

fn write_packet(stream: &mut TcpStream, req_id: i32, ptype: i32, payload: &str) -> Result<(), String> {
    let payload_bytes = payload.as_bytes();
    let length = (4 + 4 + payload_bytes.len() + 2) as i32;
    let mut buf = Vec::with_capacity(4 + length as usize);
    buf.extend_from_slice(&length.to_le_bytes());
    buf.extend_from_slice(&req_id.to_le_bytes());
    buf.extend_from_slice(&ptype.to_le_bytes());
    buf.extend_from_slice(payload_bytes);
    buf.extend_from_slice(&[0u8, 0u8]);

    stream
        .write_all(&buf)
        .and_then(|_| stream.flush())
        .map_err(|e| format!("RCON write error: {e}"))
}

fn read_packet(stream: &mut TcpStream) -> Result<(i32, String), String> {
    let mut len_buf = [0u8; 4];
    stream
        .read_exact(&mut len_buf)
        .map_err(|e| format!("RCON read length error: {e}"))?;
    let length = i32::from_le_bytes(len_buf);
    if !(10..=1_048_576).contains(&length) {
        return Err(format!("Invalid RCON packet length: {length}"));
    }

    let mut body = vec![0u8; length as usize];
    stream
        .read_exact(&mut body)
        .map_err(|e| format!("RCON read body error: {e}"))?;

    let req_id = i32::from_le_bytes([body[0], body[1], body[2], body[3]]);
    let text_end = body.len().saturating_sub(2);
    let text = String::from_utf8_lossy(&body[8..text_end]).to_string();
    Ok((req_id, text))
}
