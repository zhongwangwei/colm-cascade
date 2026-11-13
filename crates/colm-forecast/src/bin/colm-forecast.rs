//! Standalone CLI executable for colm-forecast.

use colm_forecast::{run_forecast_pipeline, ForecastConfig};
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut config = ForecastConfig::default();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--site" if i + 1 < args.len() => {
                config.site_name = args[i + 1].clone();
                i += 2;
            }
            "--lat" if i + 1 < args.len() => {
                config.latitude = args[i + 1].parse()?;
                i += 2;
            }
            "--lon" if i + 1 < args.len() => {
                config.longitude = args[i + 1].parse()?;
                i += 2;
            }
            "--past-days" if i + 1 < args.len() => {
                config.past_days = args[i + 1].parse()?;
                i += 2;
            }
            "--forecast-days" if i + 1 < args.len() => {
                config.forecast_days = args[i + 1].parse()?;
                i += 2;
            }
            "--out" if i + 1 < args.len() => {
                config.output_dir = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--help" | "-h" => {
                println!("Usage: colm-forecast [OPTIONS]");
                println!();
                println!("Options:");
                println!("  --site <NAME>          Site name [default: CN-Cng]");
                println!("  --lat <LAT>            Latitude [default: 41.79]");
                println!("  --lon <LON>            Longitude [default: 115.75]");
                println!("  --past-days <DAYS>     Past days to bridge transition [default: 5]");
                println!("  --forecast-days <DAYS> Forecast days ahead [default: 14]");
                println!("  --out <DIR>            Output directory [default: forcing]");
                println!("  -h, --help             Print help");
                return Ok(());
            }
            other => {
                eprintln!("Unknown argument: {other}. Use --help for usage.");
                std::process::exit(1);
            }
        }
    }

    let artifacts = run_forecast_pipeline(&config)?;
    println!("\n=== Pipeline Succeeded ===");
    println!("Artifact: {}", artifacts.forcing_nc_path.display());
    println!(
        "Time Range: {} to {}",
        artifacts.start_time, artifacts.end_time
    );
    println!("Total Steps: {} hours", artifacts.total_hours);

    Ok(())
}
