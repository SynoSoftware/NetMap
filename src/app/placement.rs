use crate::{
    geography::Point,
    map::{View, viewport::MAX_ZOOM},
};
use std::{io, path::Path};

/// Native workspace coordinates, passed back only to SetWindowPlacement.
/// A minimized window is a transient state; the next launch restores the bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placement {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    /// A line that the file format keeps. The next launch does not use it.
    pub maximized: bool,
    /// What the map shows; nothing while that is the whole world.
    pub view: Option<View>,
}

impl Placement {
    fn encode(self) -> String {
        let view = self.view.map_or("world".into(), |view| {
            format!(
                "{},{},{}",
                view.zoom, view.center.latitude, view.center.longitude
            )
        });
        format!(
            "NetMap window 4\n{},{},{},{}\n{}\n{view}\n",
            self.left, self.top, self.right, self.bottom, self.maximized,
        )
    }

    fn decode(text: &str) -> io::Result<Self> {
        let invalid =
            || io::Error::new(io::ErrorKind::InvalidData, "Invalid saved window placement");
        let mut lines = text.lines();
        let version = match lines.next() {
            Some("NetMap window 1") => 1,
            Some("NetMap window 2") => 2,
            Some("NetMap window 3") => 3,
            Some("NetMap window 4") => 4,
            _ => return Err(invalid()),
        };
        let mut coordinates = lines.next().ok_or_else(invalid)?.split(',');
        let mut coordinate = || {
            coordinates
                .next()
                .ok_or_else(invalid)?
                .parse::<i32>()
                .map_err(|_| invalid())
        };
        let mut value = Self {
            left: coordinate()?,
            top: coordinate()?,
            right: coordinate()?,
            bottom: coordinate()?,
            maximized: lines
                .next()
                .ok_or_else(invalid)?
                .parse()
                .map_err(|_| invalid())?,
            view: None,
        };
        if matches!(version, 2 | 3) {
            // The process pane that these versions had.
            lines.next().ok_or_else(invalid)?;
        }
        if version >= 3 {
            value.view = match lines.next().ok_or_else(invalid)? {
                "world" => None,
                line => Some(view(line).ok_or_else(invalid)?),
            };
        }
        if coordinates.next().is_some()
            || lines.next().is_some()
            || value
                .right
                .checked_sub(value.left)
                .is_none_or(|width| width <= 0)
            || value
                .bottom
                .checked_sub(value.top)
                .is_none_or(|height| height <= 0)
        {
            return Err(invalid());
        }
        Ok(value)
    }
}

fn view(line: &str) -> Option<View> {
    let mut parts = line.split(',').map(str::parse::<f64>);
    let mut part = |least: f64, most: f64| {
        let value = parts.next()?.ok()?;
        (least..=most).contains(&value).then_some(value)
    };
    let view = View {
        zoom: part(1.0, f64::from(MAX_ZOOM))? as f32,
        center: Point {
            latitude: part(-90.0, 90.0)?,
            longitude: part(-180.0, 180.0)?,
        },
    };
    parts.next().is_none().then_some(view)
}

pub(super) enum Restore {
    Pending,
    Ready(Option<Placement>),
    Applied,
}

pub(super) fn load(directory: &Path) -> io::Result<Option<Placement>> {
    let file = super::storage::File::open(directory, "window")?;
    match file.read() {
        Ok(text) => Placement::decode(&text).map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub(super) fn save(directory: &Path, desired: Placement) -> io::Result<()> {
    let file = super::storage::File::open(directory, "window")?;
    let previous = match file.read() {
        Ok(text) => Placement::decode(&text).unwrap_or(desired),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::InvalidData
            ) =>
        {
            desired
        }
        Err(error) => return Err(error),
    };
    file.commit(&previous.encode(), &desired.encode())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_placement_preserves_negative_coordinates_and_rejects_invalid_extents() {
        let value = Placement {
            left: -1800,
            top: -300,
            right: -600,
            bottom: 500,
            maximized: true,
            view: Some(View {
                zoom: 3.25,
                center: Point {
                    latitude: -12.5,
                    longitude: 101.125,
                },
            }),
        };
        assert_eq!(Placement::decode(&value.encode()).unwrap(), value);
        assert!(Placement::decode("NetMap window 1\n1,2,1,4\nfalse\n").is_err());
        assert!(Placement::decode("NetMap window 1\n-2147483648,0,2147483647,4\nfalse\n").is_err());
        assert!(Placement::decode(&(value.encode() + "extra\n")).is_err());
        let old = Placement::decode("NetMap window 1\n-1800,-300,-600,500\ntrue\n").unwrap();
        assert_eq!(
            old,
            Placement {
                view: None,
                ..value
            }
        );
        let text = value.encode().replace("window 4", "window 3");
        let old = text.replace("\ntrue\n", "\ntrue\nfalse,320\n");
        assert_eq!(Placement::decode(&old).unwrap(), value);
        let world = Placement {
            view: None,
            ..value
        };
        assert_eq!(Placement::decode(&world.encode()).unwrap(), world);
        for view in ["", "0.5,0,0", "2,91,0", "2,0,NaN", "2,0", "2,0,0,0"] {
            let text = world.encode().replace("world", view);
            assert!(Placement::decode(&text).is_err(), "{view}");
        }
    }
}
