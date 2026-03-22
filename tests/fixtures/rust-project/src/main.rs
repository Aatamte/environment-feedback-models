// Good: uses ? for error propagation
fn read_config(path: &str) -> Result<String, std::io::Error> {
    std::fs::read_to_string(path)
}

// Bad: uses unwrap
fn read_config_bad(path: &str) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn main() {
    let config = read_config("config.toml").expect("config required");
    println!("{}", config);
}
