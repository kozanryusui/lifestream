//! Window border spawn implementation lives here.

use super::*;

/// Spawns the eight border piece children for a dialog window.
///
/// `w`, `h`, `ox`, and `oy` are logical UI pixels. `ox` and `oy` shift from
/// center coordinates to the window's bottom-left local origin.
pub(crate) fn spawn_border_pieces(
    parent: &mut ChildSpawnerCommands,
    wb: &WindowBinResource,
    meshes: &mut Assets<Mesh>,
    w: f32,
    h: f32,
    ox: f32,
    oy: f32,
    layer: &RenderLayers,
    visibility: Visibility,
) {
    let tl = wb.size(&BorderPiece::TopLeft);
    let tr = wb.size(&BorderPiece::TopRight);
    let bl = wb.size(&BorderPiece::BottomLeft);
    let br = wb.size(&BorderPiece::BottomRight);

    let h_edge_w = w - tl.0 - tr.0;
    let v_edge_h = h - tl.1 - bl.1;

    let mut spawn = |piece: &BorderPiece, pw: f32, ph: f32, cx: f32, cy: f32, z: f32| {
        let mesh_handle = meshes.add(build_textured_quad(pw, ph));
        parent.spawn((
            UiWindowBorderPiece { piece: *piece },
            Mesh2d(mesh_handle),
            MeshMaterial2d(wb.material(piece).clone()),
            Transform::from_xyz(ox + cx, oy + cy, z),
            visibility,
            layer.clone(),
        ));
    };

    let corner_z = UiWindowLayer::BorderCorner.z();
    let edge_z = UiWindowLayer::BorderEdge.z();

    spawn(
        &BorderPiece::TopLeft,
        tl.0,
        tl.1,
        tl.0 / 2.0,
        h - tl.1 / 2.0,
        corner_z,
    );
    spawn(
        &BorderPiece::TopRight,
        tr.0,
        tr.1,
        w - tr.0 / 2.0,
        h - tr.1 / 2.0,
        corner_z,
    );
    spawn(
        &BorderPiece::BottomLeft,
        bl.0,
        bl.1,
        bl.0 / 2.0,
        bl.1 / 2.0,
        corner_z,
    );
    spawn(
        &BorderPiece::BottomRight,
        br.0,
        br.1,
        w - br.0 / 2.0,
        br.1 / 2.0,
        corner_z,
    );

    if h_edge_w > 0.0 {
        let te = wb.size(&BorderPiece::TopEdge);
        let be = wb.size(&BorderPiece::BottomEdge);
        spawn(
            &BorderPiece::TopEdge,
            h_edge_w,
            te.1,
            tl.0 + h_edge_w / 2.0,
            h - te.1 / 2.0,
            edge_z,
        );
        spawn(
            &BorderPiece::BottomEdge,
            h_edge_w,
            be.1,
            bl.0 + h_edge_w / 2.0,
            be.1 / 2.0,
            edge_z,
        );
    }

    if v_edge_h > 0.0 {
        let le = wb.size(&BorderPiece::LeftEdge);
        let re = wb.size(&BorderPiece::RightEdge);
        spawn(
            &BorderPiece::LeftEdge,
            le.0,
            v_edge_h,
            le.0 / 2.0,
            bl.1 + v_edge_h / 2.0,
            edge_z,
        );
        spawn(
            &BorderPiece::RightEdge,
            re.0,
            v_edge_h,
            w - re.0 / 2.0,
            br.1 + v_edge_h / 2.0,
            edge_z,
        );
    }
}
