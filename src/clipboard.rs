//! Copies text using whichever clipboard program the system has.

use std::io::{self, Write};
use std::process::{Command, Stdio};

/// Windows (from WSL), Wayland, X11. The first one that works wins.
const TOOLS: [&[&str]; 3] = [
    &["clip.exe"],
    &["wl-copy"],
    &["xclip", "-selection", "clipboard"],
];

pub fn copy(text: &str) -> Result<(), &'static str> {
    let works = |tool: &&[&str]| {
        // clip.exe garbles non-ASCII text unless it is given UTF-16.
        let bytes = if tool[0] == "clip.exe" {
            utf16(text)
        } else {
            text.as_bytes().to_vec()
        };
        run(tool, &bytes).is_ok()
    };
    if TOOLS.iter().any(works) {
        Ok(())
    } else {
        Err("copy failed: no working clip.exe, wl-copy or xclip")
    }
}

fn run(tool: &[&str], bytes: &[u8]) -> io::Result<()> {
    let mut child = Command::new(tool[0])
        .args(&tool[1..])
        .stdin(Stdio::piped())
        // Anything printed would corrupt the screen.
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Dropping stdin after writing tells the tool the text is complete.
    let written = child.stdin.take().map(|mut stdin| stdin.write_all(bytes));
    let status = child.wait()?;
    written.transpose()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("clipboard tool failed"))
    }
}

/// UTF-16 little endian with a byte order mark.
fn utf16(text: &str) -> Vec<u8> {
    std::iter::once(0xFEFF)
        .chain(text.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_utf16_with_a_byte_order_mark() {
        assert_eq!(utf16("aż"), [0xFF, 0xFE, b'a', 0, 0x7C, 0x01]);
    }
}
