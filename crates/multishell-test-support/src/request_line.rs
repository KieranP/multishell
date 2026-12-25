use std::io::Read;

/// What a client wrote, up to a newline that ends what has come, as the app reads it. Never to the
/// end alone: macOS at times leaves a blocked read asleep when the client half-closes.
pub fn read_request_line(connection: &mut impl Read) -> String {
    let mut text = Vec::new();
    let mut chunk = [0; 4096];
    while !text.ends_with(b"\n") {
        match connection.read(&mut chunk) {
            Ok(count) if count > 0 => text.extend_from_slice(&chunk[..count]),
            _ => break,
        }
    }
    String::from_utf8_lossy(&text).into_owned()
}
