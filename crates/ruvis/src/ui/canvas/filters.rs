use super::Effect;
fn matrix(rows: [[f32; 3]; 3], bias: f32, alpha: f32) -> Effect {
    let mut m = [0.; 20];
    for (i, row) in rows.iter().enumerate() {
        m[i * 5..i * 5 + 3].copy_from_slice(row);
        m[i * 5 + 4] = bias
    }
    m[18] = alpha;
    Effect::ColorMatrix(m)
}
fn diagonal(scale: f32, bias: f32, alpha: f32) -> Effect {
    matrix(
        [[scale, 0., 0.], [0., scale, 0.], [0., 0., scale]],
        bias,
        alpha,
    )
}
/// Multiply RGB by a nonnegative factor.
pub fn brightness(f: f32) -> Effect {
    diagonal(f.max(0.), 0., 1.)
}
/// Adjust contrast around half intensity.
pub fn contrast(f: f32) -> Effect {
    let f = f.max(0.);
    diagonal(f, 0.5 * (1. - f), 1.)
}
/// Invert by a fraction.
pub fn invert(f: f32) -> Effect {
    let f = f.clamp(0., 1.);
    diagonal(1. - 2. * f, f, 1.)
}
/// Multiply alpha by a fraction.
pub fn opacity(f: f32) -> Effect {
    diagonal(1., 0., f.clamp(0., 1.))
}
fn interpolate(rows: [[f32; 3]; 3], t: f32) -> Effect {
    matrix(
        core::array::from_fn(|i| {
            core::array::from_fn(|j| rows[i][j] * t + if i == j { 1. - t } else { 0. })
        }),
        0.,
        1.,
    )
}
/// Saturation multiplier.
pub fn saturate(f: f32) -> Effect {
    interpolate([[0.213, 0.715, 0.072]; 3], 1. - f.max(0.))
}
/// Desaturate by a fraction.
pub fn grayscale(f: f32) -> Effect {
    interpolate([[0.2126, 0.7152, 0.0722]; 3], f.clamp(0., 1.))
}
/// Apply a sepia tone by a fraction.
pub fn sepia(f: f32) -> Effect {
    interpolate(
        [
            [0.393, 0.769, 0.189],
            [0.349, 0.686, 0.168],
            [0.272, 0.534, 0.131],
        ],
        f.clamp(0., 1.),
    )
}
/// Rotate hue by an angle in radians.
pub fn hue_rotate(angle: f32) -> Effect {
    let (s, c) = angle.sin_cos();
    let weights = [0.213, 0.715, 0.072];
    let skew = [
        [-0.213, -0.715, 0.928],
        [0.143, 0.140, -0.283],
        [-0.787, 0.715, 0.072],
    ];
    matrix(
        core::array::from_fn(|i| {
            core::array::from_fn(|j| {
                weights[j] * (1. - c) + s * skew[i][j] + if i == j { c } else { 0. }
            })
        }),
        0.,
        1.,
    )
}

/// CSS component-transfer filters use discrete channel tables, unlike the
/// floating point color matrices in the parent module.
pub mod css {
    use super::Effect;
    fn rgb(s: f32, b: f32) -> Effect {
        Effect::ComponentTransfer([s, s, s, 1.], [b, b, b, 0.])
    }
    /// Apply a brightness multiplier.
    pub fn brightness(f: f32) -> Effect {
        rgb(f.max(0.), 0.)
    }
    /// Scale contrast around the channel midpoint.
    pub fn contrast(f: f32) -> Effect {
        let f = f.max(0.);
        rgb(f, 0.5 * (1. - f))
    }
    /// Invert each color component by a fraction.
    pub fn invert(f: f32) -> Effect {
        let f = f.clamp(0., 1.);
        rgb(1. - 2. * f, f)
    }
    /// Scale alpha independently of color.
    pub fn opacity(f: f32) -> Effect {
        Effect::ComponentTransfer([1., 1., 1., f.clamp(0., 1.)], [0.; 4])
    }
}
