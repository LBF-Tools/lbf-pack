fn main() {
    lbf_build::Resources {
        product: "LBF Pack",
        description: "LBF Pack — open, extract and create zip, 7z and tar archives",
        icon: Some("res/app.ico"),
        manifest: true,
    }
    .compile();
}
