use image::RgbaImage;

use crate::document::QualityMetrics;
use crate::export::png::rasterize_svg_to_rgba;

pub fn evaluate_svg_quality(original: &RgbaImage, svg_str: &str) -> Option<QualityMetrics> {
    let w = original.width();
    let h = original.height();
    if w == 0 || h == 0 {
        return None;
    }

    let rendered = rasterize_svg_to_rgba(svg_str, w, h).ok()?;
    let orig_raw = original.as_raw();
    let rend_raw = rendered.as_raw();
    let n = (w * h) as usize;

    let mut mse_sum = 0.0f64;
    let mut accurate_pixels = 0usize;

    // Composite over white if comparing RGBA cleanly, or compare RGBA directly weighted by alpha
    let mut orig_luma = Vec::with_capacity(n);
    let mut rend_luma = Vec::with_capacity(n);

    for i in 0..n {
        let o = &orig_raw[i * 4..i * 4 + 4];
        let r = &rend_raw[i * 4..i * 4 + 4];

        let oa = o[3] as f64 / 255.0;
        let ra = r[3] as f64 / 255.0;

        // Compare premultiplied-over-white sRGB so transparent background differences are accurate
        let or_w = o[0] as f64 * oa + 255.0 * (1.0 - oa);
        let og_w = o[1] as f64 * oa + 255.0 * (1.0 - oa);
        let ob_w = o[2] as f64 * oa + 255.0 * (1.0 - oa);

        let rr_w = r[0] as f64 * ra + 255.0 * (1.0 - ra);
        let rg_w = r[1] as f64 * ra + 255.0 * (1.0 - ra);
        let rb_w = r[2] as f64 * ra + 255.0 * (1.0 - ra);

        let dr = or_w - rr_w;
        let dg = og_w - rg_w;
        let db = ob_w - rb_w;
        let da = (o[3] as f64 - r[3] as f64).abs();

        mse_sum += (dr * dr + dg * dg + db * db) / 3.0;
        let max_diff = dr.abs().max(dg.abs()).max(db.abs()).max(da);
        if max_diff <= 15.0 {
            accurate_pixels += 1;
        }

        orig_luma.push(0.2126 * or_w + 0.7152 * og_w + 0.0722 * ob_w);
        rend_luma.push(0.2126 * rr_w + 0.7152 * rg_w + 0.0722 * rb_w);
    }

    let mse = mse_sum / n as f64;
    let rmse = mse.sqrt();
    let psnr_db = if mse < 1e-9 {
        99.9
    } else {
        10.0 * (255.0 * 255.0 / mse).log10()
    };

    let ssim = compute_windowed_ssim(w as usize, h as usize, &orig_luma, &rend_luma);
    let pixel_accuracy_pct = (accurate_pixels as f64 * 100.0) / n as f64;

    Some(QualityMetrics {
        rmse,
        psnr_db,
        ssim,
        pixel_accuracy_pct,
    })
}

fn compute_windowed_ssim(w: usize, h: usize, a: &[f64], b: &[f64]) -> f64 {
    let win = 8usize;
    if w < win || h < win {
        return 1.0;
    }
    let c1 = (0.01 * 255.0) * (0.01 * 255.0);
    let c2 = (0.03 * 255.0) * (0.03 * 255.0);

    let step = 4usize;
    let mut sum = 0.0f64;
    let mut count = 0usize;

    let mut y = 0usize;
    while y + win <= h {
        let mut x = 0usize;
        while x + win <= w {
            let mut ma = 0.0;
            let mut mb = 0.0;
            let n = (win * win) as f64;
            for dy in 0..win {
                let row = (y + dy) * w + x;
                for dx in 0..win {
                    ma += a[row + dx];
                    mb += b[row + dx];
                }
            }
            ma /= n;
            mb /= n;

            let mut va = 0.0;
            let mut vb = 0.0;
            let mut cov = 0.0;
            for dy in 0..win {
                let row = (y + dy) * w + x;
                for dx in 0..win {
                    let da = a[row + dx] - ma;
                    let db = b[row + dx] - mb;
                    va += da * da;
                    vb += db * db;
                    cov += da * db;
                }
            }
            va /= n;
            vb /= n;
            cov /= n;

            let num = (2.0 * ma * mb + c1) * (2.0 * cov + c2);
            let den = (ma * ma + mb * mb + c1) * (va + vb + c2);
            sum += num / den;
            count += 1;

            x += step;
        }
        y += step;
    }

    if count == 0 {
        1.0
    } else {
        (sum / count as f64).clamp(0.0, 1.0)
    }
}
