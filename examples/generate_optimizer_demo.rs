fn main() {
    let d = gemcraft::optimizer::demo();
    std::fs::write(
        "assets/examples/Optimizer Demo.gemcraft",
        gemcraft::persistence::encode(&d).unwrap(),
    )
    .unwrap();
}
