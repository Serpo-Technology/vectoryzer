mod samples;
mod server;

use std::path::PathBuf;

use clap::{Arg, ArgAction, Command};
use vectoryzer_core::{
    DxfExportOptions, Preset, StackingMode, VectorizeConfig, export_dxf, export_eps, export_pdf,
    export_png, render_svg, vectorize_bytes, vectorize_image,
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Command::new("vectoryzer")
        .about("High-accuracy raster-to-vector converter powered by a planar Vector Graph engine")
        .version(env!("CARGO_PKG_VERSION"))
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new("convert")
                .about("Convert a raster image to SVG, PDF, EPS, DXF, or PNG")
                .arg(Arg::new("input").required(true).help("Input raster image path"))
                .arg(
                    Arg::new("output")
                        .short('o')
                        .long("output")
                        .required(true)
                        .help("Output file path"),
                )
                .arg(
                    Arg::new("format")
                        .short('f')
                        .long("format")
                        .help("Output format: svg, pdf, eps, dxf, png (defaults to output extension)"),
                )
                .arg(
                    Arg::new("preset")
                        .short('p')
                        .long("preset")
                        .default_value("logo")
                        .help("Preset: logo, illustration, photo, bw, cad"),
                )
                .arg(Arg::new("colors").long("colors").help("Max palette colors (or 'auto')"))
                .arg(Arg::new("speckle").long("speckle").help("Minimum speckle pixel area"))
                .arg(Arg::new("tolerance").long("tolerance").help("Curve fit tolerance in px"))
                .arg(Arg::new("corner").long("corner").help("Corner angle threshold in degrees"))
                .arg(
                    Arg::new("gap-filler")
                        .long("gap-filler")
                        .action(ArgAction::SetTrue)
                        .help("Enable internal boundary gap filler"),
                )
                .arg(
                    Arg::new("no-gap-filler")
                        .long("no-gap-filler")
                        .action(ArgAction::SetTrue)
                        .help("Disable internal boundary gap filler"),
                )
                .arg(
                    Arg::new("stacked")
                        .long("stacked")
                        .action(ArgAction::SetTrue)
                        .help("Use stacked back-to-front region layering"),
                )
                .arg(
                    Arg::new("remove-bg")
                        .long("remove-bg")
                        .action(ArgAction::SetTrue)
                        .help("Auto-remove border-connected background"),
                )
                .arg(
                    Arg::new("scale")
                        .long("scale")
                        .default_value("2.0")
                        .help("PNG export scale factor"),
                ),
        )
        .subcommand(
            Command::new("serve")
                .about("Start the Vectoryzer Studio HTTP server & Web UI")
                .arg(Arg::new("host").long("host").default_value("127.0.0.1"))
                .arg(Arg::new("port").long("port").default_value("3000"))
                .arg(Arg::new("web-dir").long("web-dir").default_value("web/dist")),
        )
        .subcommand(
            Command::new("benchmark")
                .about("Run accuracy & speed benchmark across all built-in sample images"),
        );

    let matches = cli.get_matches();

    match matches.subcommand() {
        Some(("convert", sub)) => run_convert(sub),
        Some(("serve", sub)) => {
            let host = sub.get_one::<String>("host").unwrap();
            let port: u16 = sub.get_one::<String>("port").unwrap().parse()?;
            let web_dir = PathBuf::from(sub.get_one::<String>("web-dir").unwrap());
            server::run_server(host, port, web_dir).await
        }
        Some(("benchmark", _)) => run_benchmark(),
        _ => unreachable!(),
    }
}

fn parse_preset(s: &str) -> anyhow::Result<Preset> {
    match s.to_ascii_lowercase().as_str() {
        "logo" => Ok(Preset::Logo),
        "illustration" => Ok(Preset::Illustration),
        "photo" => Ok(Preset::Photo),
        "bw" | "black_and_white" | "black-and-white" => Ok(Preset::BlackAndWhite),
        "cad" => Ok(Preset::Cad),
        other => anyhow::bail!("unknown preset '{other}' (expected logo|illustration|photo|bw|cad)"),
    }
}

fn run_convert(sub: &clap::ArgMatches) -> anyhow::Result<()> {
    let input = PathBuf::from(sub.get_one::<String>("input").unwrap());
    let output = PathBuf::from(sub.get_one::<String>("output").unwrap());

    let preset = parse_preset(sub.get_one::<String>("preset").unwrap())?;
    let mut config = VectorizeConfig::from_preset(preset);

    if let Some(c) = sub.get_one::<String>("colors") {
        if c.eq_ignore_ascii_case("auto") {
            config.max_colors = None;
        } else {
            config.max_colors = Some(c.parse()?);
        }
    }
    if let Some(s) = sub.get_one::<String>("speckle") {
        config.min_speckle_area = s.parse()?;
    }
    if let Some(t) = sub.get_one::<String>("tolerance") {
        config.curve_tolerance = t.parse()?;
    }
    if let Some(c) = sub.get_one::<String>("corner") {
        config.corner_threshold_deg = c.parse()?;
    }
    if sub.get_flag("gap-filler") {
        config.gap_filler.enabled = true;
    }
    if sub.get_flag("no-gap-filler") {
        config.gap_filler.enabled = false;
    }
    if sub.get_flag("stacked") {
        config.stacking_mode = StackingMode::Stacked;
    }
    if sub.get_flag("remove-bg") {
        config.remove_background = true;
    }

    let format = sub
        .get_one::<String>("format")
        .map(|s| s.to_ascii_lowercase())
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
        })
        .unwrap_or_else(|| "svg".to_string());

    let bytes = std::fs::read(&input)?;
    let (_, doc) = vectorize_bytes(&bytes, &config)?;

    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }

    match format.as_str() {
        "svg" => {
            std::fs::write(&output, render_svg(&doc, &config))?;
        }
        "pdf" => {
            std::fs::write(&output, export_pdf(&doc, &config))?;
        }
        "eps" => {
            std::fs::write(&output, export_eps(&doc, &config))?;
        }
        "dxf" => {
            std::fs::write(&output, export_dxf(&doc, DxfExportOptions::default()))?;
        }
        "png" => {
            let scale: f32 = sub.get_one::<String>("scale").unwrap().parse()?;
            std::fs::write(&output, export_png(&doc, &config, scale)?)?;
        }
        other => anyhow::bail!("unsupported format '{other}'"),
    }

    let q_str = doc
        .metrics
        .quality
        .as_ref()
        .map(|q| {
            format!(
                " | PSNR {:.2} dB | SSIM {:.4} | Acc {:.1}%",
                q.psnr_db, q.ssim, q.pixel_accuracy_pct
            )
        })
        .unwrap_or_default();

    println!(
        "Vectorized {} -> {} ({}x{}, {} colors, {} regions, {} segments, {} primitives in {:.1} ms{})",
        input.display(),
        output.display(),
        doc.width,
        doc.height,
        doc.palette.len(),
        doc.metrics.region_count,
        doc.metrics.segment_count,
        doc.metrics.primitive_count,
        doc.metrics.processing_ms,
        q_str
    );

    Ok(())
}

fn run_benchmark() -> anyhow::Result<()> {
    println!(
        "{:<20} {:<10} {:>8} {:>7} {:>8} {:>9} {:>10} {:>9} {:>8} {:>8}",
        "Sample", "Size", "Time(ms)", "Colors", "Regions", "Segments", "Primitives", "PSNR(dB)", "SSIM", "Acc(%)"
    );
    println!("{}", "-".repeat(106));

    for info in samples::list_samples() {
        let img = samples::render_sample_rgba(info.id).unwrap();
        let cfg = VectorizeConfig::from_preset(info.recommended_preset);
        let doc = vectorize_image(&img, &cfg)?;
        let q = doc.metrics.quality.as_ref().unwrap();
        println!(
            "{:<20} {:<10} {:>8.1} {:>7} {:>8} {:>9} {:>10} {:>9.2} {:>8.4} {:>7.2}%",
            info.id,
            format!("{}x{}", doc.width, doc.height),
            doc.metrics.processing_ms,
            doc.palette.len(),
            doc.metrics.region_count,
            doc.metrics.segment_count,
            doc.metrics.primitive_count,
            q.psnr_db,
            q.ssim,
            q.pixel_accuracy_pct
        );
    }

    Ok(())
}
