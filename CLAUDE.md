# mindproject

Reading or editing .mind maps: use `scripts/mindctl`, never the raw JSON (it is ~4x larger).
`scripts/mindctl --help` for commands. Run `scripts/mindctl FILE -d 2` first on big maps;
use `batch` for several edits. The script builds mindctl into .tools/ when missing or stale
(needs cargo; in a fresh Linux VM install rustup first). On the Mac, `mindctl` may also be on
PATH via the app bundle.
