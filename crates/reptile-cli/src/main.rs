use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use reptile_gdal::{Options, info, init, run};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
};
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    Info {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        stats: bool,
    },
    Cog {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        output: PathBuf,
        #[arg(long, default_value = "deflate")]
        compression: String,
        #[arg(long, default_value_t = 512)]
        block_size: u32,
        #[arg(long, default_value = "average")]
        resampling: String,
        #[arg(long, default_value_t = 0)]
        threads: usize,
    },
    Tile(Box<Tile>),
}
#[derive(Args, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Tile {
    #[arg(long)]
    #[serde(skip)]
    config: Option<PathBuf>,
    #[arg(long)]
    input: Option<PathBuf>,
    #[arg(long)]
    ortho: Option<PathBuf>,
    #[arg(long)]
    output_epsg: Option<u32>,
    #[arg(long)]
    output: Option<PathBuf>,
    #[arg(long)]
    format: Option<String>,
    #[arg(long)]
    scheme: Option<String>,
    #[arg(long)]
    min_zoom: Option<u32>,
    #[arg(long)]
    max_zoom: Option<u32>,
    #[arg(long)]
    tile_size: Option<u32>,
    #[arg(long)]
    quality: Option<u8>,
    #[arg(long)]
    threads: Option<usize>,
    #[arg(long,num_args=0..=1,default_missing_value="true")]
    gpu: Option<bool>,
    #[arg(long)]
    memory_limit: Option<usize>,
    #[arg(long)]
    cache: Option<usize>,
    #[arg(long)]
    metatile: Option<u32>,
    #[arg(long)]
    resampling: Option<String>,
    #[arg(long)]
    mode: Option<String>,
    #[arg(long)]
    low: Option<f64>,
    #[arg(long)]
    high: Option<f64>,
    #[arg(long,num_args=0..=1,default_missing_value="true")]
    skip_empty: Option<bool>,
    #[arg(long,num_args=0..=1,default_missing_value="true")]
    resume: Option<bool>,
    #[arg(long,num_args=0..=1,default_missing_value="true")]
    overwrite: Option<bool>,
    #[arg(long,num_args=0..=1,default_missing_value="true")]
    lossless: Option<bool>,
}
fn main() -> Result<()> {
    init();
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    match Cli::parse().command {
        Command::Info { input, json, stats } => {
            let v = info(&input, stats)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?)
            } else {
                println!(
                    "{} | {} | {} | {} bands | CRS {} | bounds {}",
                    input.display(),
                    v["driverShortName"],
                    v["size"],
                    v["bands"].as_array().unwrap().len(),
                    v["crs"],
                    v["bounds"]
                )
            }
        }
        Command::Cog {
            input,
            output,
            compression,
            block_size,
            resampling,
            threads,
        } => {
            let options = Options {
                mode: "cog".into(),
                input,
                output,
                format: compression,
                tile_size: block_size,
                resampling,
                threads,
                ..Default::default()
            };
            let stop = Arc::new(AtomicU8::new(0));
            let token = stop.clone();
            ctrlc::set_handler(move || token.store(2, Ordering::Relaxed))?;
            let report = run(&options, &stop, |p| eprintln!("{}%", p.zoom_done / 10))?;
            println!("{}", serde_json::to_string_pretty(&report)?)
        }
        Command::Tile(t) => {
            let mut v = if let Some(path) = &t.config {
                serde_json::from_slice(&std::fs::read(path)?)?
            } else {
                serde_json::json!({})
            };
            for (k, value) in serde_json::to_value(&t)?.as_object().unwrap() {
                if !value.is_null() {
                    v.as_object_mut()
                        .context("Expected configuration object")?
                        .insert(k.clone(), value.clone());
                }
            }
            let options: Options = serde_json::from_value(v)?;
            let stop = Arc::new(AtomicU8::new(0));
            let token = stop.clone();
            ctrlc::set_handler(move || token.store(2, Ordering::Relaxed))?;
            let report = run(&options, &stop, |p| {
                eprintln!("{} / {}", p.generated + p.skipped, p.total)
            })?;
            println!("{}", serde_json::to_string_pretty(&report)?)
        }
    }
    Ok(())
}
