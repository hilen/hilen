//! A click on a tray icon that the inspector plays, for a headless run,
//! which has no system tray to click, see `hilen-inspect tray`.

use anyhow::{Result, bail};

use super::{ON_CLICK, TrayClick, clicked};
use crate::{
    deps::hreads::assert_main_thread,
    gm::flat::{Point, Rect},
};

/// Plays a click on the icon `wanted`, or on the only icon of the app, the
/// way the system reports one. The icon is taken as 24 points wide at the
/// top of the first screen, so the panel opens under it there. Gives the id
/// of the icon.
pub(crate) fn play_click(wanted: Option<u64>) -> Result<u64> {
    assert_main_thread();
    let id = pick_icon(ON_CLICK.get_mut().keys().copied().collect(), wanted)?;
    clicked(
        id,
        TrayClick {
            icon:  Some(Rect::new(100.0, 0.0, 24.0, 24.0)),
            point: Point::new(112.0, 12.0),
        },
    );
    Ok(id)
}

/// The icon of `ids` a played click goes to.
fn pick_icon(mut ids: Vec<u64>, wanted: Option<u64>) -> Result<u64> {
    ids.sort_unstable();
    match (wanted, ids.as_slice()) {
        (Some(id), _) if ids.contains(&id) => Ok(id),
        (Some(id), _) => bail!("The app has no tray icon {id}, its icons are {ids:?}"),
        (None, []) => bail!("The app has no tray icon"),
        (None, [id]) => Ok(*id),
        (None, _) => bail!(
            "The app has {} tray icons, {ids:?}, name 1 with --icon",
            ids.len()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::pick_icon;

    #[test]
    fn the_only_icon_gets_the_click() {
        assert_eq!(pick_icon(vec![7], None).unwrap(), 7);
    }

    #[test]
    fn a_named_icon_gets_the_click_among_several() {
        assert_eq!(pick_icon(vec![3, 1, 2], Some(2)).unwrap(), 2);
    }

    #[test]
    fn no_icon_and_several_icons_with_no_name_are_errors() {
        assert_eq!(
            pick_icon(vec![], None).unwrap_err().to_string(),
            "The app has no tray icon"
        );
        assert_eq!(
            pick_icon(vec![2, 1], None).unwrap_err().to_string(),
            "The app has 2 tray icons, [1, 2], name 1 with --icon"
        );
    }

    #[test]
    fn a_name_the_app_does_not_have_is_an_error() {
        assert_eq!(
            pick_icon(vec![1], Some(5)).unwrap_err().to_string(),
            "The app has no tray icon 5, its icons are [1]"
        );
    }
}
