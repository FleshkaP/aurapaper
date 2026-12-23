use crate::core::types::MonitorInfo;

#[derive(Debug, Clone, Copy)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub fn detect_monitors() -> Vec<(MonitorInfo, MonitorRect)> {
    if let Ok(list) = display_info::DisplayInfo::all() {
        if !list.is_empty() {
            return list
                .into_iter()
                .enumerate()
                .map(|(idx, d)| {
                    let w = d.width.max(1);
                    let h = d.height.max(1);
                    let name = if d.is_primary {
                        format!("Монитор {} (Основной)", idx + 1)
                    } else {
                        format!("Монитор {}", idx + 1)
                    };
                    let info = MonitorInfo {
                        id: idx + 1,
                        name,
                        resolution: format!("{w}x{h}"),
                        active_wallpaper_id: None,
                    };
                    let rect = MonitorRect {
                        x: d.x,
                        y: d.y,
                        width: w,
                        height: h,
                    };
                    (info, rect)
                })
                .collect();
        }
    }

    vec![(
        MonitorInfo {
            id: 1,
            name: "Монитор 1".into(),
            resolution: "1920x1080".into(),
            active_wallpaper_id: None,
        },
        MonitorRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        },
    )]
}