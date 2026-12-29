{
 use std::sync::atomic::{AtomicU32,Ordering::SeqCst};
 static LAST:AtomicU32=AtomicU32::new(u32::MAX);
 static START:std::sync::OnceLock<std::time::Instant>=std::sync::OnceLock::new();
 if let Ok(n)=std::env::var("LAB_COUNT"){
 let n=n.parse::<u32>().unwrap();
 let k=crate::SEQ.load(SeqCst);
 #[cfg(feature="full")] let hits=[_stats.skia_draws[0],_stats.skia_draws[1],_stats.skia_shadows]; #[cfg(not(feature="full"))] let hits=[0;3]; static SEEN:AtomicU32=AtomicU32::new(0);
 #[cfg(feature="retained")]
 eprintln!("R {k} {} {} {} {} {}",_stats.skia_fallback,_stats.retained_draws,_stats.skia_blurs,_stats.regions.len(),screen.render_cache_bytes());
 let [width,height]=screen.physical_size().map(|n|n as usize);
 assert_eq!(screen.pixels().len(),width*height);
 let actual=screen.pixels().get(40*width+width-55).copied().unwrap_or(0)&0xffffff;
 eprintln!("P {k} {actual:x} {} {:?}",_stats.present_time.unwrap_or_default().as_micros(),hits);
 let desired=if k%2==0 {0x1165cc}else{0x14b878};
 if actual!=desired{SEEN.store(k,SeqCst);}
 else if LAST.load(SeqCst)!=k{
 let t=START.get_or_init(std::time::Instant::now).elapsed().as_micros();
 #[cfg(feature="full")]
 let hits=[_stats.skia_draws[0],_stats.skia_draws[1],_stats.skia_shadows];
 #[cfg(not(feature="full"))]
 let hits=[0;3];
 eprintln!("F {k} {t} {} {} {} {} {}",_stats.present_time.unwrap_or_default().as_micros(),_stats.paint_time.as_micros(),hits[0],hits[1],hits[2]);
 LAST.store(k,SeqCst);
 if k==n{
 eprintln!("size {:?}",screen.physical_size());
 std::fs::write("last.raw",screen.pixels().iter().flat_map(|p|p.to_le_bytes()).collect::<Vec<_>>()).unwrap();
 w.close();
 }else if k==0{
 let worker=w.clone();
 std::thread::spawn(move||{
 use ruvis::ui::Input;
 use std::{thread::sleep,time::Duration};
 sleep(Duration::from_millis(900));
 let x=match std::env::args().nth(1).as_deref(){Some("edit")=>100,Some("scroll")=>365,_=>220};
 for i in 1..=n{
 eprintln!("I {i} {}",START.get().unwrap().elapsed().as_micros());
 worker.input(Input::Down(x,115));
 sleep(Duration::from_millis(4));
 worker.input(Input::Up(x,115));
 for _ in 0..24000{if LAST.load(SeqCst)==i{break}sleep(Duration::from_millis(1));}
 if LAST.load(SeqCst)!=i{worker.close();break}
 }
 });
 }
 }
 }
}
