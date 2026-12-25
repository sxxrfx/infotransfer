use infotransfer::voice::Voice;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let ids = std::fs::read(&a[1]).unwrap();
    let noise: Vec<f32> = std::fs::read(&a[2]).unwrap().chunks(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    let file = std::fs::read("data/voice.bin").unwrap();
    let t = std::time::Instant::now();
    let v = Voice::new(&file).unwrap();
    println!("load {:?}", t.elapsed());
    let mut fill = |b: &mut [f32]| b.iter_mut().enumerate().for_each(|(i, x)| *x = noise.get(i).copied().unwrap_or(0.0));
    let mut s = v.speak(&ids, 1.0, &mut fill);
    let mut times: Vec<_> = (0..30).map(|_| { let t = std::time::Instant::now(); s = v.speak(&ids, 1.0, &mut fill); t.elapsed().as_secs_f64() * 1e3 }).collect();
    times.sort_by(f64::total_cmp);
    println!("{} samples, median {:.1} ms, best {:.1}", s.samples.len(), times[15], times[0]);
    std::fs::write(&a[3], s.samples.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>()).unwrap();
    println!("{:?}", s.steps);
}
