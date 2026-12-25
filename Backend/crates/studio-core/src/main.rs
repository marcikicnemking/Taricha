//! Prints what the AI panel's "Find local models" scan sees on this computer.
use studio_core::Core;

fn main() {
    if !studio_core::reads_a_pdf() {
        scan();
    }
}

#[tokio::main]
async fn scan() {
    let core = Core::new();
    let started = std::time::Instant::now();
    let scan = core.scan_local_models().await;
    println!("scan took {:.1}s (WSL with NAT: {})", started.elapsed().as_secs_f32(), scan.wsl_nat);
    for s in &scan.servers {
        println!("running   {} at {}: {:?}", s.name, s.base_url, s.models);
    }
    for i in &scan.installed {
        println!("installed {} in {}: {} model(s), e.g. {:?}", i.app, i.path, i.models.len(), i.models.first());
    }
}
