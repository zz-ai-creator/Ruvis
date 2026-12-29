use super::*;

#[test]
#[ignore = "Requires Windows Skia GPU and RUVIS_TEST_LUID"]
fn prepared_display_ownership() {
    let adapter = Some(std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap());
    let prepare = || prepare_display(adapter).join().unwrap().unwrap().0;
    let prepared = prepare();
    assert!(Driver::offscreen(adapter).is_err());
    // Abandoning a completed request releases its reservation.
    drop(prepared);
    let lease = prepare().attach();
    let mut driver = Driver::offscreen(adapter).unwrap();
    drop(lease);
    assert!(prepare_display(adapter).join().unwrap().is_err());
    driver.begin([2, 2]).unwrap();
    driver
        .submit(|canvas| {
            canvas.clear(sk::Color::RED);
        })
        .unwrap();
    let mut out = [0; 4];
    driver.read_rgb(&mut out).unwrap();
    assert_eq!(out, [0xff0000; 4]);
    drop(driver);
    drop(prepare());
}

#[test]
#[ignore = "Requires Windows and a Vulkan driver"]
fn skia_offscreen_preserves_orientation_after_resize() {
    let mut driver = Driver::offscreen(None).unwrap();
    for [w, h] in [[33, 17], [10, 9], [33, 17]] {
        driver.begin([w, h]).unwrap();
        driver
            .submit(|canvas| {
                canvas.clear(sk::Color::BLUE);
                let mut paint = sk::Paint::default();
                paint.set_color(sk::Color::RED);
                canvas.draw_rect(sk::Rect::from_xywh(0., 0., w as f32, 2.), &paint);
            })
            .unwrap();
        let mut out = vec![0; (w * h) as usize];
        driver.read_rgb(&mut out).unwrap();
        for (i, color) in out.iter().enumerate() {
            let expected = if i < 2 * w as usize {
                0xff0000
            } else {
                0x0000ff
            };
            assert_eq!(*color, expected, "{w}x{h} at {i}");
        }
    }
}

#[test]
#[ignore = "Requires Windows Skia GPU and RUVIS_TEST_LUID"]
fn compare_rounded_clips_across_skia_backends() {
    let adapter = std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap();
    let mut driver = Driver::offscreen(Some(adapter)).unwrap();
    eprintln!("adapter {adapter} renderer {}", driver.renderer);
    for side in [40, 80] {
        let size = side as usize;
        let rect = sk::Rect::from_wh(side as f32, side as f32);
        let radius = side as f32 * 0.5;
        let shape = sk::RRect::new_rect_xy(rect, radius, radius);
        let probe = if side == 40 { 13 } else { 31 };
        for operation in ["rrect", "clip", "path", "oval", "clip-layer"] {
            let draw = |canvas: &sk::Canvas| {
                canvas.clear(sk::Color::WHITE);
                let save = canvas.save();
                let mut paint = sk::Paint::default();
                paint.set_anti_alias(true).set_color(sk::Color::BLACK);
                match operation {
                    "rrect" => {
                        canvas.draw_rrect(shape, &paint);
                    }
                    "oval" => {
                        canvas.draw_oval(rect, &paint);
                    }
                    "path" => {
                        canvas.draw_path(&sk::Path::oval(rect, None), &paint);
                    }
                    _ => {
                        canvas.clip_rrect(shape, None, true);
                        if operation == "clip-layer" {
                            canvas.save_layer(&sk::canvas::SaveLayerRec::default());
                        }
                        canvas.draw_rect(rect, &paint);
                    }
                }
                canvas.restore_to_count(save);
            };
            let mut cpu = vec![0; size * size * 4];
            let info = sk::ImageInfo::new(
                (side, side),
                sk::ColorType::RGBA8888,
                sk::AlphaType::Premul,
                None,
            );
            {
                let mut surface =
                    sk::surfaces::wrap_pixels(&info, &mut cpu, size * 4, None).unwrap();
                draw(surface.canvas());
            }
            driver.begin([side, side]).unwrap();
            driver.submit(draw).unwrap();
            let mut gpu = vec![0u32; size * size];
            driver.read_rgb(&mut gpu).unwrap();
            assert_eq!(gpu[0], 0xffffff);
            assert_eq!(gpu[(size + 1) * (size / 2)], 0);
            let mut count = 0;
            let mut peak = 0;
            for (pixel, bytes) in gpu.iter().zip(cpu.as_chunks::<4>().0) {
                let gray = (pixel & 255) as u8;
                assert_eq!(*pixel, u32::from(gray) * 0x10101);
                let delta = gray.abs_diff(bytes[0]);
                if delta > 0 {
                    count += 1;
                }
                peak = peak.max(delta);
            }
            eprintln!(
                "side={side} op={operation} x={probe} cpu={} gpu={} changed={count} peak={peak}",
                cpu[4 * probe],
                gpu[probe] & 255
            );
        }
    }
}

// Exercise synchronized and immediate presentation with the same retained image.
#[test]
#[ignore = "Requires a Windows desktop with a Vulkan driver"]
#[allow(deprecated)]
fn preserve_pixels_between_posts() {
    use winit::{event_loop::EventLoop, platform::windows::EventLoopBuilderExtWindows};
    let events = EventLoop::builder().with_any_thread(true).build().unwrap();
    for immediate in [false, true] {
        let window = Arc::new(
            events
                .create_window(
                    Window::default_attributes()
                        .with_inner_size(winit::dpi::PhysicalSize::new(160, 90)),
                )
                .unwrap(),
        );
        let mut driver = Driver::open(window, None).unwrap();
        let error = std::thread::spawn(|| Driver::offscreen(None).err())
            .join()
            .unwrap();
        assert_eq!(
            error.as_deref(),
            Some("Vulkan device reserved on another event thread")
        );
        driver.set_immediate(immediate).unwrap();
        driver.begin([160, 90]).unwrap();
        let path = driver.partial();
        if immediate {
            assert!(!path)
        }
        driver.clear([0, 0, 160, 90], [1., 0., 0., 1.]);
        driver.present().unwrap();
        driver.begin([160, 90]).unwrap();
        driver.clear([7, 9, 20, 18], [0., 1., 0., 1.]);
        driver.clear([42, 34, 68, 62], [0., 0., 1., 1.]);
        assert_eq!(
            driver.canvas().unwrap().image_info().dimensions(),
            (160, 90).into()
        );
        driver.present().unwrap();
        driver.begin([160, 90]).unwrap();
        let mut pixels = vec![0; 160 * 90];
        driver.read_rgb(&mut pixels).unwrap();
        for (i, pixel) in pixels.iter().enumerate() {
            let expected = match (i % 160, i / 160) {
                (7..20, 9..18) => 0x00ff00,
                (42..68, 34..62) => 0x0000ff,
                _ => 0xff0000,
            };
            assert_eq!(*pixel, expected, "partial={path}, pixel={i}");
        }
        driver.present().unwrap();
    }
}

#[test]
#[ignore = "Requires Vulkan hardware"]
fn asynchronous_rgba_keeps_the_queued_extent_and_pixels() {
    let mut driver = Driver::offscreen(None).unwrap();
    assert!(driver.request_pixels().is_err());
    driver.begin([17, 3]).unwrap();
    driver.clear([0, 0, 17, 3], [1., 0., 0., 1.]);
    driver.clear([0, 0, 17, 1], [0., 0., 1., 1.]);
    assert_eq!(driver.request_pixels().unwrap(), 17 * 3 * 4);
    assert!(driver.request_pixels().is_err());
    driver.begin([4, 4]).unwrap();
    driver.clear([0, 0, 4, 4], [0., 1., 0., 1.]);
    let deadline = Instant::now() + Duration::from_secs(5);
    let (size, data) = loop {
        if let Some(result) = driver.poll_pixels().unwrap() {
            break result;
        }
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    };
    assert_eq!(size, [17, 3]);
    assert_eq!(data.len(), 17 * 3 * 4);
    for (i, pixel) in data.as_chunks::<4>().0.iter().copied().enumerate() {
        assert_eq!(
            pixel,
            if i < 17 {
                [0, 0, 255, 255]
            } else {
                [255, 0, 0, 255]
            }
        );
    }
    assert!(driver.poll_pixels().unwrap().is_none());
    if driver.vk.timestamp.is_some() {
        assert_eq!(driver.start_timer(), (true, None));
        driver
            .submit(|c| {
                c.clear(sk::Color::RED);
            })
            .unwrap();
        driver.end_timer();
        driver.finish().unwrap();
        let (active, elapsed) = driver.start_timer();
        assert!(active && elapsed.is_some());
        driver.end_timer();
    }
}
