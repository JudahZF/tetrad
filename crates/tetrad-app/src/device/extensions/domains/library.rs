//! (O) The runner sees setlist IDs, never file paths or preset bytes.
use super::{
    Action, Device, Platform, Result, State, check_revision, current, field, invalid, letter,
    preset, unavailable,
};
use crate::device::{Effect, FACTORY_SETLIST, PresetRef, bringup::RunOptions};
use serde_json::{Value as Json, json};
use std::hash::{DefaultHasher, Hash, Hasher};
use tetrad_extensions::protocol::Operation as Op;
use tetrad_library::stock::StockLibrary;
use tetrad_storage::media::check_name;
use tetrad_ui::{MediaEntry, MediaFolder};

fn stock(state: &State) -> Result<&StockLibrary> {
    state
        .library
        .as_ref()
        .map(|library| &library.presets)
        .ok_or_else(|| unavailable("library is closed"))
}

fn current_id(state: &State) -> String {
    match state.settings.settings().last_preset.setlist.as_deref() {
        Some(FACTORY_SETLIST) => "factory".to_owned(),
        Some(path) => format!("user:{}", path.rsplit('/').next().unwrap_or_default()),
        None => state
            .library
            .as_ref()
            .and_then(|library| preset::setlist(&library.presets, None).ok())
            .map_or_else(String::new, |setlist| format!("user:{}", setlist.name)),
    }
}

pub(super) fn summary(state: &State) -> Json {
    state.current.as_ref().map_or(Json::Null, |loaded| {
        json!({
            "revision":state.current.revision().to_string(),
            "setlist":current_id(state),
            "index":state.performance.footswitch.current_preset,
            "name":loaded.preset.name.as_deref().unwrap_or_default(),
            "dirty":state.preset_dirty(), "scene":letter(loaded.deployment.scene().index()),
        })
    })
}

fn user_setlist(library: &StockLibrary, id: &str) -> Result<tetrad_library::stock::Setlist> {
    let name = id
        .strip_prefix("user:")
        .ok_or_else(|| invalid("unknown user setlist"))?;
    check_name(name).map_err(|_| invalid("invalid setlist"))?;
    preset::setlist(library, Some(name)).map_err(|_| unavailable("unknown user setlist"))
}

fn clean(state: &State) -> Result<()> {
    if state.preset_dirty() {
        return Err(unavailable("save the current preset first"));
    }
    Ok(())
}

fn check_save(state: &State, params: &Json, options: &RunOptions) -> Result<()> {
    check_revision(state, params)?;
    if current(state)?.path.is_none()
        || state.settings.settings().last_preset.setlist.as_deref() == Some(FACTORY_SETLIST)
    {
        return Err(unavailable("save requires an existing user preset"));
    }
    if options.refusal(&Effect::SavePreset(None)).is_some() {
        return Err(unavailable("preset saving disabled"));
    }
    Ok(())
}

pub(super) fn recall_or_save<P: Platform>(
    device: &mut Device<P>,
    method: Op,
    params: &Json,
) -> Result<Json> {
    let state = &device.state;
    if method == Op::PresetsSave {
        check_save(state, params, &device.options)?;
        device
            .save_preset(None, None, Default::default())
            .map_err(|_| unavailable("preset save failed"))?;
        return Ok(Json::Null);
    }
    clean(state)?;
    let (id, index) = if method == Op::PresetsStep {
        current(state)?;
        let step = field::<i8>(params, "step")?;
        if !matches!(step, -1 | 1) {
            return Err(invalid("step must be -1 or 1"));
        }
        let index = state
            .performance
            .footswitch
            .current_preset
            .checked_add_signed(i32::from(step))
            .and_then(|index| u8::try_from(index).ok())
            .ok_or_else(|| unavailable("end of setlist"))?;
        (current_id(state), index)
    } else {
        (field(params, "setlist")?, field::<u8>(params, "index")?)
    };
    let library = stock(state)?;
    let (path, slots) = if id == "factory" {
        (FACTORY_SETLIST.to_owned(), library.factory_slots())
    } else {
        let setlist = user_setlist(library, &id)?;
        (setlist.path, library.slots(&setlist.name))
    };
    let slots = slots.map_err(|_| unavailable("setlist unavailable"))?;
    if slots.get(usize::from(index)).is_none_or(Option::is_none) {
        return Err(unavailable("empty preset slot"));
    }
    let target = PresetRef {
        setlist: Some(path),
        index: u32::from(index),
    };
    if device
        .options
        .refusal(&Effect::LoadPreset(target.clone()))
        .is_some()
    {
        return Err(unavailable("preset recall disabled"));
    }
    device
        .load_preset(&target, true)
        .map_err(|_| unavailable("preset recall failed"))?;
    Ok(Json::Null)
}

pub(super) fn edit(state: &State, method: Op, params: &Json) -> Result<Action> {
    clean(state)?;
    let library = stock(state)?;
    let setlist = user_setlist(library, field(params, "setlist")?)?.name;
    let slot = usize::from(field::<u8>(params, "index")?);
    if method == Op::LibraryCopyPreset {
        let to = user_setlist(library, field(params, "to")?)?.name;
        return Ok(Action::CopyPreset {
            from: setlist,
            slot,
            to,
            remove: false,
        });
    }
    let name: &str = field(params, "name")?;
    // The restricted preset-name keyboard (C, 0xa26840).
    if !(4..=20).contains(&name.len())
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " !#$%&'()-@^_{}~".contains(c))
    {
        return Err(invalid("invalid preset name"));
    }
    let name = tetrad_media::user::simplify_name(name);
    if name.len() < 4 {
        return Err(invalid("invalid preset name"));
    }
    Ok(Action::RenamePreset {
        setlist,
        slot,
        name,
    })
}

/// Cursors are tied to the ordered IDs of one collection. Only decode metadata
/// for the requested page, even on a large media library.
fn page<T: Hash>(
    params: &Json,
    domain: impl Hash,
    rows: &[T],
    render: impl Fn(&T) -> Json,
) -> Result<Json> {
    let limit = if params.get("limit").is_some() {
        field::<u8>(params, "limit")?
    } else {
        20
    };
    if !(1..=64).contains(&limit) {
        return Err(invalid("limit must be 1 to 64"));
    }
    let mut hash = DefaultHasher::new();
    (domain, rows).hash(&mut hash);
    let key = format!("{:016x}", hash.finish());
    let start = if params.get("cursor").is_some() {
        field::<&str>(params, "cursor")?
            .split_once(':')
            .filter(|(id, _)| *id == key)
            .and_then(|(_, offset)| offset.parse::<usize>().ok())
            .filter(|&offset| offset < rows.len())
            .ok_or_else(|| invalid("invalid or stale cursor"))?
    } else {
        0
    };
    let end = start.saturating_add(usize::from(limit)).min(rows.len());
    let items = rows[start..end].iter().map(render).collect::<Vec<_>>();
    let next = (end < rows.len()).then(|| format!("{key}:{end}"));
    Ok(json!({"items":items,"nextCursor":next}))
}

pub(super) fn list(state: &State, method: Op, params: &Json) -> Result<Json> {
    let library = stock(state)?;
    if method == Op::LibrarySetlists {
        let setlists = library
            .setlists()
            .map_err(|_| unavailable("setlists unavailable"))?;
        let mut rows = Vec::new();
        if library.factory_slots().is_ok() {
            rows.push(("factory".to_owned(), "Factory Library"));
        }
        rows.extend(
            setlists
                .iter()
                .map(|s| (format!("user:{}", s.name), s.name.as_str())),
        );
        return page(
            params,
            method,
            &rows,
            |(id, name)| json!({"id":id,"name":name}),
        );
    }
    let id = field::<&str>(params, "setlist")?;
    let slots = if id == "factory" {
        library.factory_slots()
    } else {
        library.slots(&user_setlist(library, id)?.name)
    }
    .map_err(|_| unavailable("setlist unavailable"))?;
    let rows = slots
        .into_iter()
        .enumerate()
        .filter_map(|(i, path)| path.map(|p| (i, p)))
        .collect::<Vec<_>>();
    page(params, id, &rows, |(index, path)| {
        let sidecar = library.sidecar(path).ok().flatten();
        let name = sidecar
            .as_ref()
            .and_then(|s| s.text("name"))
            .or_else(|| std::path::Path::new(path).file_stem()?.to_str())
            .unwrap_or_default();
        json!({"index":index,"name":name})
    })
}

/// The device already maintains a bounded, decrypted list of display names for
/// the picker. No IR samples or capture data enter the extension bridge.
pub(super) fn media(entries: &[MediaEntry], method: Op, params: &Json) -> Result<Json> {
    let folder = if method == Op::LibraryCaptures {
        MediaFolder::MyCaptures
    } else {
        MediaFolder::MyIrs
    };
    let rows = entries
        .iter()
        .filter(|entry| entry.folder == folder)
        .map(|entry| (&entry.value, &entry.name))
        .collect::<Vec<_>>();
    page(
        params,
        method,
        &rows,
        |(id, name)| json!({"id":id,"name":name}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_requires_a_filed_user_preset_an_unchanged_revision_and_persistence() {
        let mut state = super::super::tests::loaded();
        let read = |state: &State| json!({"revision":summary(state)["revision"]});
        let blank = read(&state);
        assert!(check_save(&state, &blank, &RunOptions::STOCK).is_err());
        state.current.get_mut().as_mut().unwrap().path =
            Some("/media/p4/Presets/Test/Lead.pb".into());
        assert!(check_save(&state, &blank, &RunOptions::STOCK).is_err());
        let saved = read(&state);
        assert!(check_save(&state, &saved, &RunOptions::STOCK).is_ok());
        let probe = RunOptions::bringup(
            crate::device::bringup::Stage::Full,
            Default::default(),
            Default::default(),
        );
        assert!(check_save(&state, &saved, &probe).is_err());
        state
            .settings
            .update(|settings| settings.last_preset.setlist = Some(FACTORY_SETLIST.into()));
        assert!(check_save(&state, &saved, &RunOptions::STOCK).is_err());
    }

    #[test]
    fn pages_render_only_requested_rows_and_reject_stale_or_foreign_cursors() {
        let rows = ["clean", "lead", "bass"];
        let first = page(&json!({"limit":2}), "setlist A", &rows, |s| {
            assert_ne!(*s, "bass");
            json!(s)
        })
        .unwrap();
        assert_eq!(first["items"], json!(["clean", "lead"]));
        let next = json!({"cursor":first["nextCursor"]});
        let read =
            |query: &Json, group: &str, values: &[&str]| page(query, group, values, |s| json!(s));
        assert_eq!(
            read(&next, "setlist A", &rows).unwrap(),
            json!({"items":["bass"],"nextCursor":null})
        );
        assert!(read(&next, "setlist B", &rows).is_err());
        assert!(read(&next, "setlist A", &["lead", "clean", "bass"]).is_err());
        for limit in [json!(0), json!(65), json!(4_294_967_296_u64), Json::Null] {
            assert!(read(&json!({"limit":limit}), "setlist A", &rows).is_err());
        }
    }
}
