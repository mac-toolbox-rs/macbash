# cargo and rustc. cargo keeps its files in $HOME/.cargo; they are the settings and the crates that it fetched.
export CARGO=/usr/bin/cargo
[ -e "$HOME/.cargo/config.toml" ] || { mkdir -p "$HOME/.cargo"; cp /usr/lib/rust/config.toml "$HOME/.cargo/config.toml"; }
