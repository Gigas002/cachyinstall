fn main() {
    let name = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "world".to_owned());
    println!("{}", libcachyinstall::greet(&name));

    #[cfg(feature = "extra")]
    println!("{}", libcachyinstall::extra_greet(&name));
}

#[cfg(test)]
mod tests {
    #[test]
    fn main_logic_works() {
        assert_eq!(libcachyinstall::greet("world"), "Hello, world!");
    }
}
