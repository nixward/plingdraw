//! Stage 0 Verification Tests:
//! - Confirms RPCEmu Extended `!Draw` target artifacts & AIF header layout on this host
//! - Confirms offscreen `kurbo` + `tiny-skia` vector rendering pipeline works deterministically

use kurbo::{BezPath, Point, Rect};
use plingdraw::drawfile::{
    DRAW_MAJOR_VERSION, DrawBBox, DrawColor, DrawDocument, DrawObject, PathObject, PathStyle,
};
use plingdraw::render::{ViewTransform, render_document_to_pixmap};
use std::path::Path;

const RPCEMU_DRAW_DIR: &str =
    "/home/nick/RPCEmu/machines/New Machine/hostfs/!Boot/RO350Hook/Apps/!Draw";

#[test]
fn stage0_rpcemu_draw_artifacts_and_aif_header_present() {
    let draw_dir = Path::new(RPCEMU_DRAW_DIR);
    if !draw_dir.exists() {
        // Allow running in isolated CI/sandbox environments without ~/RPCEmu mounted.
        return;
    }

    for required in [
        "!RunImage,ff8",
        "Templates,fec",
        "Sprites,ff9",
        "!Sprites,ff9",
        "Messages",
        "!Run,feb",
    ] {
        assert!(
            draw_dir.join(required).is_file(),
            "missing expected !Draw artifact: {required}"
        );
    }

    // Verify AIF executable header facts on !RunImage,ff8
    let aif = std::fs::read(draw_dir.join("!RunImage,ff8")).expect("read !RunImage,ff8");
    assert!(aif.len() > 64);
    let swi_exit = u32::from_le_bytes(aif[0x10..0x14].try_into().unwrap());
    let image_base = u32::from_le_bytes(aif[0x28..0x2C].try_into().unwrap());
    assert_eq!(swi_exit, 0xEF00_0011, "AIF +0x10 should be SWI OS_Exit");
    assert_eq!(
        image_base, 0x0000_8000,
        "AIF +0x28 image base should be 0x8000"
    );
}

#[test]
fn stage0_offscreen_kurbo_tiny_skia_render_smoke_test() {
    let mut path = BezPath::new();
    path.move_to(Point::new(0.0, 0.0));
    path.line_to(Point::new(10_000.0, 0.0));
    path.line_to(Point::new(10_000.0, 10_000.0));
    path.line_to(Point::new(0.0, 10_000.0));
    path.close_path();

    let bbox = DrawBBox {
        x0: 0,
        y0: 0,
        x1: 10_000,
        y1: 10_000,
    };

    let doc = DrawDocument {
        major_version: DRAW_MAJOR_VERSION,
        minor_version: 0,
        creator: *b"plingdraw   ",
        bbox,
        objects: vec![DrawObject::Path(PathObject {
            bbox,
            fill: DrawColor::from_rgb(220, 40, 30),
            outline: DrawColor::BLACK,
            outline_width: 640,
            style: PathStyle::default(),
            path,
        })],
    };

    let view = ViewTransform::fit_bounds(Rect::new(0.0, 0.0, 10_000.0, 10_000.0), 128, 128, 12.0);
    let pixmap = render_document_to_pixmap(&doc, 128, 128, [255, 255, 255, 255], view)
        .expect("offscreen pixmap should allocate and render");

    let center_px = pixmap.pixel(64, 64).expect("center pixel");
    assert_eq!(
        (center_px.red(), center_px.green(), center_px.blue()),
        (220, 40, 30),
        "center of filled square should match RISC OS ColourTrans RGB"
    );
}
