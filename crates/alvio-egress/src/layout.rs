//! Multi-participant grid and active-speaker layout geometry and FFmpeg filter graphs.

/// Pixel rectangle for a single participant tile inside a composited recording canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridTile {
    pub index: usize,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Complete grid layout calculation for `1..=9` participant slots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridGeometry {
    pub cols: usize,
    pub rows: usize,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub tiles: Vec<GridTile>,
}

fn align_even(v: u32) -> u32 {
    (v & !1).max(2)
}

/// Computes balanced even-aligned tile coordinates for `1..=9` participant slots.
pub fn compute_grid_geometry(slots: usize, canvas_width: u32, canvas_height: u32) -> GridGeometry {
    let clamped = slots.clamp(1, 9);
    let cw = align_even(canvas_width.max(16));
    let ch = align_even(canvas_height.max(16));

    let (cols, rows) = match clamped {
        1 => (1, 1),
        2 => (2, 1),
        3..=4 => (2, 2),
        5..=6 => (3, 2),
        _ => (3, 3),
    };

    let tile_w = align_even(cw / (cols as u32));
    let tile_h = align_even(ch / (rows as u32));
    let mut tiles = Vec::with_capacity(clamped);

    for idx in 0..clamped {
        let col = (idx % cols) as u32;
        let row = (idx / cols) as u32;
        tiles.push(GridTile {
            index: idx,
            x: col * tile_w,
            y: row * tile_h,
            width: tile_w,
            height: tile_h,
        });
    }

    GridGeometry {
        cols,
        rows,
        canvas_width: cw,
        canvas_height: ch,
        tiles,
    }
}

fn append_audio_filter(parts: &mut Vec<String>, audio_inputs: usize) {
    if audio_inputs == 1 {
        parts.push("[0:a]anull[aout]".to_string());
    } else if audio_inputs > 1 {
        let labels: String = (0..audio_inputs).map(|i| format!("[{i}:a]")).collect();
        parts.push(format!(
            "{labels}amix=inputs={audio_inputs}:duration=longest:dropout_transition=2[aout]"
        ));
    }
}

/// Builds an FFmpeg `-filter_complex` string arranging `video_inputs` in a matte `#09090B` grid.
pub fn build_grid_filter_complex(
    video_inputs: usize,
    audio_inputs: usize,
    canvas_width: u32,
    canvas_height: u32,
) -> String {
    let mut parts = Vec::new();
    if video_inputs > 0 {
        let geo = compute_grid_geometry(video_inputs, canvas_width, canvas_height);
        for (i, tile) in geo.tiles.iter().enumerate() {
            let out_label = if geo.tiles.len() == 1 {
                "vout".to_string()
            } else {
                format!("v{i}")
            };
            parts.push(format!(
                "[{i}:v]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=#09090B,setsar=1,fps=30[{out_label}]",
                w = tile.width,
                h = tile.height,
            ));
        }

        if geo.tiles.len() > 1 {
            let labels: String = (0..geo.tiles.len()).map(|i| format!("[v{i}]")).collect();
            let layout_coords = geo
                .tiles
                .iter()
                .map(|t| format!("{}_{}", t.x, t.y))
                .collect::<Vec<_>>()
                .join("|");
            parts.push(format!(
                "{labels}xstack=inputs={n}:layout={layout_coords}:fill=#09090B[vout]",
                n = geo.tiles.len()
            ));
        }
    }

    append_audio_filter(&mut parts, audio_inputs);
    parts.join(";")
}

/// Builds an FFmpeg `-filter_complex` string with a 75% active-speaker stage and 25% vertical rail.
pub fn build_speaker_filter_complex(
    video_inputs: usize,
    audio_inputs: usize,
    canvas_width: u32,
    canvas_height: u32,
) -> String {
    if video_inputs <= 1 {
        return build_grid_filter_complex(video_inputs, audio_inputs, canvas_width, canvas_height);
    }

    let cw = align_even(canvas_width.max(32));
    let ch = align_even(canvas_height.max(32));
    let main_w = align_even((cw * 3) / 4);
    let side_w = align_even(cw.saturating_sub(main_w));
    let side_count = (video_inputs - 1).min(8);
    let side_h = align_even(ch / (side_count as u32));

    let mut parts = Vec::new();
    parts.push(format!(
        "[0:v]scale={main_w}:{ch}:force_original_aspect_ratio=decrease,pad={main_w}:{ch}:(ow-iw)/2:(oh-ih)/2:color=#09090B,setsar=1,fps=30[vmain]"
    ));

    for i in 1..=side_count {
        let out_label = format!("vs{i}");
        parts.push(format!(
            "[{i}:v]scale={side_w}:{side_h}:force_original_aspect_ratio=decrease,pad={side_w}:{side_h}:(ow-iw)/2:(oh-ih)/2:color=#09090B,setsar=1,fps=30[{out_label}]"
        ));
    }

    if side_count > 1 {
        let labels: String = (1..=side_count).map(|i| format!("[vs{i}]")).collect();
        parts.push(format!(
            "{labels}vstack=inputs={side_count},pad={side_w}:{ch}:0:0:color=#09090B[vside]"
        ));
    } else {
        parts.push(format!("[vs1]pad={side_w}:{ch}:0:0:color=#09090B[vside]"));
    }

    parts.push("[vmain][vside]hstack=inputs=2[vout]".to_string());
    append_audio_filter(&mut parts, audio_inputs);
    parts.join(";")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_grid_geometry_dimensions_and_bounds() {
        for (slots, expected_cols, expected_rows) in
            [(1, 1, 1), (2, 2, 1), (4, 2, 2), (6, 3, 2), (9, 3, 3)]
        {
            let geo = compute_grid_geometry(slots, 1280, 720);
            assert_eq!(geo.cols, expected_cols);
            assert_eq!(geo.rows, expected_rows);
            assert_eq!(geo.tiles.len(), slots);
            for tile in &geo.tiles {
                assert_eq!(tile.width % 2, 0);
                assert_eq!(tile.height % 2, 0);
                assert!(tile.x + tile.width <= geo.canvas_width);
                assert!(tile.y + tile.height <= geo.canvas_height);
            }
        }
    }

    #[test]
    fn test_grid_and_speaker_filter_graphs() {
        let g1 = build_grid_filter_complex(1, 1, 1280, 720);
        assert!(g1.contains("[vout]"));
        assert!(!g1.contains("xstack"));
        assert!(g1.contains("[0:a]anull[aout]"));

        let g4 = build_grid_filter_complex(4, 4, 1280, 720);
        assert!(g4.contains("xstack=inputs=4:layout=0_0|640_0|0_360|640_360:fill=#09090B[vout]"));
        assert!(g4.contains("amix=inputs=4:duration=longest:dropout_transition=2[aout]"));

        let s4 = build_speaker_filter_complex(4, 4, 1280, 720);
        assert!(s4.contains("vstack=inputs=3,pad="));
        assert!(s4.contains("[vside]"));
        assert!(s4.contains("[vmain][vside]hstack=inputs=2[vout]"));
        assert!(s4.contains("amix=inputs=4"));

        let s2 = build_speaker_filter_complex(2, 2, 1280, 720);
        assert!(!s2.contains("vstack"));
        assert!(s2.contains("[vs1]pad="));
        assert!(s2.contains("[vmain][vside]hstack=inputs=2[vout]"));
    }
}
