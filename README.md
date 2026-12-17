# Edutor

Independent keyboard- and mouse-friendly terminal editor, written in Rust.

Three interaction profiles will share one editing engine: Classic, Helix2 and Vim.

The persistent text, document and shared command cores are implemented and
tested, including Unicode-aware movement, multiple selections, atomic
transactions, Undo/Redo, progressive file opening and early edit handoff.
The interactive editor and remaining file lifecycle are still in development;
this is not yet a usable editor.

## Documentation

- [Requirements](REQUIREMENTS.md)
- [Architecture](ARCHITECTURE.md)
- [Project status](PROJECT_STATUS.md)
- [Build and testing](BUILD.md)
- [Changelog](CHANGELOG.md)
