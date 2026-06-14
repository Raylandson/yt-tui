# Agent Rules

The following rules apply to any agentic interaction within this project:

1. **No Automatic Commits**: Do not automatically commit changes to the Git repository. Only execute `git commit` when explicitly instructed to do so by the user.
2. **Rebuild After Changes**: Always rebuild the project after making any code changes, fixes, or updates.
3. **Build and Install**: When building the project, follow the instructions in the README.md (e.g., `cargo build --release`) and copy the compiled binary to the system `$PATH` (e.g., `cp target/release/yt-tui ~/.local/bin/yt-tui`).
4. **Clean Builds and Warnings**: Fix all warnings and errors from `cargo check` and `cargo clippy` after every change to keep the codebase clean.
