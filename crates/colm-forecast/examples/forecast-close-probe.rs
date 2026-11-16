//! Production forcing writers exercised by scripts/test-netcdf-close-faults.py.
use anyhow::{bail, Context, Result};
use colm_forecast::{
    write_point_forcing_nc, write_regional_forcing_nc_with_meta, BoundingBox, HourlyData,
    RegionalGridSpec, RegionalHourlyGrid, SpatialDomainKind,
};
use std::path::Path;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let [_, mode, path] = args.as_slice() else {
        bail!("usage: forecast-close-probe point|regional PATH");
    };
    let data = HourlyData {
        time: vec!["2026-11-12T00:00".into(), "2026-11-12T01:00".into()],
        precipitation: vec![Some(1.0), Some(2.0)],
        ..Default::default()
    };
    match mode.as_str() {
        "point" => write_point_forcing_nc(&data, 29.0, 116.0, Path::new(path))?,
        "regional" => {
            let spec = RegionalGridSpec::build(
                SpatialDomainKind::Bbox,
                BoundingBox::validated(29.0, 116.0, 29.25, 116.25)?,
                Some(0.25),
                None,
            )?;
            let grid = RegionalHourlyGrid::from_active_series(
                spec.clone(),
                vec![data; spec.active_count()],
            )?;
            write_regional_forcing_nc_with_meta(&grid, Path::new(path), "fixture", "close probe")?;
        }
        _ => bail!("unknown forecast probe mode: {mode}"),
    }
    println!("writer returned success");
    let file = netcdf::open(path).context("forcing writer produced an unreadable file")?;
    anyhow::ensure!(
        file.dimension("time")
            .context("missing time dimension")?
            .len()
            == 2
    );
    file.close()?;
    Ok(())
}
