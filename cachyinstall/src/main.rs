fn main() {
    println!(
        "{} categories",
        libcachyinstall::catalog::Catalog::builtin()
            .categories
            .len()
    );
}
