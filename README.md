<p align="center">
  <img src="docs/images/kendan-banner.png" alt="Kendan — Capture. Mark. Share." width="800">
</p>

# Kendan

**Capture. Mark. Share.**

Kendan is a fast, native screenshot editor built in Rust. Capture a region, annotate the important parts, then copy or save the result.

## Tools

- Select, pencil, line and arrow
- Rectangle and ellipse
- Blur and pixelate
- Number stamps and text
- Undo and redo
- Copy and PNG export

## Use

macOS currently provides native screen capture. On first launch, grant Screen Recording permission:

```sh
python3 scripts/bundle-macos.py
open -n "target/macos/Kendan.app" --args request-permission
```

Open the editor with:

```sh
cargo run --release -p kendan -- gui --monitor 0
```

Or use the bundled app:

```sh
open -n "target/macos/Kendan.app" --args gui
```

## Develop

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

## License

Kendan is licensed under [GPL-3.0-or-later](LICENSE). Third-party asset notices are preserved in their respective directories.
