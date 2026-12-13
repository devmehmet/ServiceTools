//! Creates a demo project: `cargo run -p project-store --example demo -- <dir> <wsdl>...`
fn main() {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(args.next().expect("dir"));
    let mut p = project_store::Project::create(&dir, "Demo").expect("create");
    for wsdl in args {
        let added = p.add_wsdl(&wsdl, &soap_core::FileFetcher).expect("add wsdl");
        println!("added {added:?}");
    }
}
