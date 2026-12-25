//! Where Discord's own Direct3D renderer draws a frame of a window on Windows, for the animated
//! background: `fn(out, renderer: &mut Renderer, scene: &Scene, background: u8) -> out`.
//!
//! `background` is GPUI's `WindowBackgroundAppearance`. For 0, an opaque window, the frame is
//! cleared to opaque white before anything is painted, for the others to nothing; Discord's window
//! is opaque, so a translucent panel shows white and never what lies under the frame. Read on
//! Stable 2.0.102170 and Canary 2.0.102219: the function is the one that names the renderer's
//! damage log target, and hands `background` on as the third argument of the drawing itself.

use crate::{Found, index::Index};

/// The log target only that function names.
const TARGET: &[u8] = b"gpui_renderer_d3d11::directx_renderer::discord_damage";
/// How many of its first instructions are looked at for the argument handed on.
const HEAD: usize = 32;

/// The function that draws a frame.
pub fn frame_draw(ix: &Index<'_>) -> Found<usize> {
    let draw = ix.literal(TARGET).one("frame drawing")?;
    let code = ix
        .image
        .read(draw.start, draw.size())
        .ok_or("the frame drawing is not in the image")?;
    if hands_on_the_background(code) {
        Ok(draw.start)
    } else {
        Err(format!(
            "the frame drawing at {:#x} does not hand its fourth argument on",
            draw.start
        ))
    }
}

/// Whether the function at `code` moves `r9d`, its fourth argument on Win64, to `r8d`, its first
/// call's third, before it calls anything.
fn hands_on_the_background(code: &[u8]) -> bool {
    use iced_x86::{Decoder, DecoderOptions, Mnemonic, OpKind, Register};
    let mut decoder = Decoder::new(64, code, DecoderOptions::NONE);
    decoder
        .iter()
        .take(HEAD)
        .take_while(|ins| ins.mnemonic() != Mnemonic::Call)
        .any(|ins| {
            ins.mnemonic() == Mnemonic::Mov
                && ins.op0_register() == Register::R8D
                && ins.op1_kind() == OpKind::Register
                && ins.op1_register() == Register::R9D
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fourth_argument_goes_on_as_the_third_of_the_first_call() {
        // push rsi; mov rcx, rdx; mov rdx, r8; mov r8d, r9d; call
        let handed = [
            0x56, 0x48, 0x89, 0xD1, 0x4C, 0x89, 0xC2, 0x45, 0x89, 0xC8, 0xE8, 0, 0, 0, 0,
        ];
        assert!(hands_on_the_background(&handed));
        // The call comes first.
        let late = [0xE8, 0, 0, 0, 0, 0x45, 0x89, 0xC8];
        assert!(!hands_on_the_background(&late));
    }
}
