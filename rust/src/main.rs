//! lazurus: generative marker-grid images (Rust port of the Python `lazurus` package).
//!
//! Command line (Python: `cli.py`):
//!
//! ```text
//! lazurus render                          # defaults, seed 42 -> lazurus-42.png
//! lazurus render --seed 7 -o out.png
//! lazurus render -u 12 --json             # params from universe sample 12 (+ sidecar JSON)
//! lazurus render -p '{"cols":14,"palette":"riso"}' --scale 2
//! ```

mod canvas;
mod noise;
mod params;
mod render;
mod rng;
mod universe;

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use clap::{Args, Parser, Subcommand};

use params::Params;
use render::Renderer;
use universe::{sample_universe, DEFAULT_MUTATE};

/// Generate lazurus marker-grid images.
#[derive(Parser)]
#[command(name = "lazurus", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Render a single sample to a PNG.
    Render(RenderArgs),
}

#[derive(Args)]
struct RenderArgs {
    /// Random seed [default: 42, or 1000 + 37 * N with --universe N]
    #[arg(long)]
    seed: Option<u64>,

    /// Draw the parameters from universe sample N
    #[arg(short = 'u', long, value_name = "N")]
    universe: Option<u64>,

    /// How far universe samples move from the defaults (0..1): the chance each parameter is sampled
    #[arg(long, default_value_t = DEFAULT_MUTATE)]
    mutate: f64,

    /// JSON parameter overrides, applied on top of the defaults or the universe sample,
    /// e.g. '{"cols": 14, "palette": "riso"}'
    #[arg(short = 'p', long, value_name = "JSON")]
    params: Option<String>,

    /// Render scale; 1 = 1710x1696
    #[arg(long, default_value_t = 1.0)]
    scale: f64,

    /// Output PNG path [default: lazurus-SEED.png, or sample-NNN.png with --universe]
    #[arg(short = 'o', long, value_name = "PATH")]
    out: Option<PathBuf>,

    /// Also write a sidecar JSON file (same name, .json) with the seed and parameters
    #[arg(long)]
    json: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Render(args) => render(args),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

/// `lazurus render`. Python: `_cmd_render`.
fn render(args: RenderArgs) -> Result<(), Box<dyn Error>> {
    if !(args.scale > 0.0) {
        return Err(format!("--scale must be greater than 0, got {}", args.scale).into());
    }
    if !(0.0..=1.0).contains(&args.mutate) {
        return Err(format!("--mutate must be between 0 and 1, got {}", args.mutate).into());
    }

    // Parameters: defaults or a universe sample, then any -p overrides on top.
    let mut params = match args.universe {
        Some(n) => sample_universe(n, args.mutate),
        None => Params::default(),
    };
    if let Some(json) = &args.params {
        params = params.with_overrides(json)?;
    }
    let seed = args.seed.unwrap_or(match args.universe {
        Some(n) => 1000 + 37 * n,
        None => 42,
    });
    let out = args.out.unwrap_or_else(|| match args.universe {
        Some(n) => PathBuf::from(format!("sample-{n:03}.png")),
        None => PathBuf::from(format!("lazurus-{seed}.png")),
    });

    let start = Instant::now();
    let image = Renderer::new(params.clone(), seed).render(args.scale);
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    image.save_png(&out)?;
    if args.json {
        let sidecar = serde_json::json!({
            "seed": seed,
            "universe": args.universe,
            "scale": args.scale,
            "params": params,
        });
        std::fs::write(out.with_extension("json"), serde_json::to_string_pretty(&sidecar)?)?;
    }
    println!(
        "wrote {} ({}x{}) in {:.1}s",
        out.display(),
        image.width(),
        image.height(),
        start.elapsed().as_secs_f64()
    );
    Ok(())
}
