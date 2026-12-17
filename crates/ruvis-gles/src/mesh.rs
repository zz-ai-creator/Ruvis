//! Convex, opaque border sides. The horizontal bands underpaint the
//! diagonal joins. Vertical trapezoids carry signed edge distances.
use super::*;
type Point = [f32; 2];
type Ink = [f32; 4];
pub(super) fn eligible(q: &Instance) -> bool {
    let [l, t, r, b] = q[1];
    let [left, top, right, bottom] = q[8];
    q[5] == [0.; 4]
        && q[7][1] == 1.
        && [2, 3, 4, 6].iter().all(|&i| q[i][3] == 1.)
        && q[8].iter().all(|v| *v >= 1. && v.fract() == 0.)
        && left + right < r - l
        && top + bottom < b - t
}
fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: Point, b: Point) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}
fn triangle(batch: &mut Vec<Instance>, ink: Ink, vertices: [[f32; 4]; 3]) {
    let mut instance = [[0.; 4]; 9];
    instance[..3].copy_from_slice(&vertices);
    instance[3] = ink;
    batch.push(instance);
}
fn side(batch: &mut Vec<Instance>, ink: Ink, poly: [Point; 4]) {
    // Divide the convex side into two triangles to find its area centroid
    // in local coordinates, keeping translations out of the cross products.
    let origin = poly[1];
    let mut center = [0.; 2];
    let mut area = 0.;
    for j in 2..4 {
        let a = sub(poly[j], origin);
        let b = sub(poly[(j + 1) % 4], origin);
        let weight = cross(a, b);
        area += weight;
        for i in 0..2 {
            center[i] += (a[i] + b[i]) * weight;
        }
    }
    for i in 0..2 {
        center[i] = origin[i] + center[i] / (3. * area);
    }
    for j in 0..4 {
        let a = poly[j];
        let b = poly[(j + 1) % 4];
        let v = sub(b, a);
        let len2 = v[0] * v[0] + v[1] * v[1];
        let d = (cross(sub(center, a), v).powi(2) / len2).sqrt();
        let normal = [-v[1] / len2.sqrt(), v[0] / len2.sqrt()];
        let out = |p: Point| [p[0] + normal[0], p[1] + normal[1], -1., 0.];
        let pt = |p: Point| [p[0], p[1], 0., 0.];
        if v[0] != 0. {
            triangle(batch, ink, [out(a), pt(a), pt(b)]);
            triangle(batch, ink, [out(b), out(a), pt(b)]);
        }
        triangle(batch, ink, [[center[0], center[1], d, 0.], pt(b), pt(a)]);
    }
}
pub(super) fn draw(driver: &mut Driver, q: Instance) {
    let [l, t, r, b] = q[1];
    let [left, top, right, bottom] = q[8];
    let batch = &mut driver.batch;
    for (y, z, ink) in [(t, t + top, q[2]), (b - bottom, b, q[4])] {
        let a = [l, y, 1., 0.];
        let e = [r, y, 1., 0.];
        let c = [l, z, 1., 0.];
        let d = [r, z, 1., 0.];
        triangle(batch, ink, [a, e, c]);
        triangle(batch, ink, [c, e, d]);
    }
    side(
        batch,
        q[6],
        [[l, t], [l, b], [l + left, b - bottom], [l + left, t + top]],
    );
    side(
        batch,
        q[3],
        [
            [r - right, t + top],
            [r - right, b - bottom],
            [r, b],
            [r, t],
        ],
    );
    let [x, y, end, bottom] = q[0].map(|v| v as i32);
    let g = &driver.gl;
    // SAFETY: the current VAO reads one fixed-size instance per triangle.
    // The buffer receives a copy before the staging vector is reused.
    unsafe {
        let bytes = std::slice::from_raw_parts(
            batch.as_ptr().cast::<u8>(),
            std::mem::size_of_val(batch.as_slice()),
        );
        g.use_program(Some(driver.mesh));
        g.enable(gl::SCISSOR_TEST);
        g.scissor(
            x,
            if driver.egl.partial {
                driver.size[1] - bottom
            } else {
                y
            },
            end - x,
            bottom - y,
        );
        g.buffer_data_u8_slice(gl::ARRAY_BUFFER, bytes, gl::STREAM_DRAW);
        g.draw_arrays_instanced(gl::TRIANGLES, 0, 3, batch.len() as i32);
        g.disable(gl::SCISSOR_TEST);
        g.use_program(Some(if driver.filling {
            driver.fill
        } else {
            driver.program
        }));
    }
    batch.clear();
    driver.calls += 1;
}
