use super::*;
use windows_registry::CURRENT_USER;

pub const KEY: &str = r"Software\Windows Pulse";

pub fn save(path: &str, app: &Monitor, placement: Placement) -> Result<()> {
    let key = CURRENT_USER.create(path)?;
    key.set_u32("X", placement.x.cast_unsigned())?;
    key.set_u32("Y", placement.y.cast_unsigned())?;
    key.set_u32("Width", placement.width.cast_unsigned())?;
    key.set_u32("Height", placement.height.cast_unsigned())?;
    key.set_u32("Maximized", placement.maximized.into())?;
    key.set_u32("Performance", app.performance.into())?;
    key.set_u32("Smooth", app.smooth.into())?;
    key.set_string("Arrangement", app.model.arrangement.label())?;
    key.set_string("Sort", app.model.sort.label())?;
    key.set_u32("Ascending", app.model.ascending.into())?;
    for ((column, default), width) in dashboard::COLUMNS.into_iter().zip(app.widths) {
        let name = format!("Width {}", column.label());
        if width != default
            && let ColumnWidth::Fixed(value) = width
        {
            key.set_string(name, value.to_string())?;
        } else {
            _ = key.remove_value(name);
        }
    }
    Ok(())
}

pub fn load(path: &str, app: &mut Monitor) -> Option<Placement> {
    if app.mode == Mode::Demo {
        return None;
    }
    app.settings = Some(path.to_string());
    let key = CURRENT_USER.open(path).ok()?;
    let enabled = |name| key.get_u32(name).ok() == Some(1);
    app.performance = enabled("Performance");
    app.smooth = enabled("Smooth");
    if let Ok(name) = key.get_string("Arrangement")
        && let Some(mode) = Arrangement::ALL.into_iter().find(|a| a.label() == name)
    {
        app.model.arrangement = mode;
    }
    let sort = key.get_string("Sort").ok();
    for (index, (column, _)) in dashboard::COLUMNS.into_iter().enumerate() {
        if sort.as_deref() == Some(column.label()) {
            app.model.sort = column;
            app.model.ascending = enabled("Ascending");
        }
        if let Ok(text) = key.get_string(format!("Width {}", column.label()))
            && let Ok(width) = text.parse::<f32>()
            && (24.0..=16384.0).contains(&width)
        {
            app.widths[index] = ColumnWidth::Fixed(width);
        }
    }
    let get = |name| key.get_u32(name).ok().map(u32::cast_signed);
    let frame = Placement {
        x: get("X")?,
        y: get("Y")?,
        width: get("Width")?,
        height: get("Height")?,
        maximized: enabled("Maximized"),
    };
    ((1..=16384).contains(&frame.width) && (1..=16384).contains(&frame.height)).then_some(frame)
}
