# MauMauGram (Xerife TeleDisco + CloneChat)

Aplicação desktop e daemon CLI em **Rust + Go** (zero JavaScript, TypeScript, Node.js, Electron ou GramJS) para **Windows x64** e **Linux Debian / ZorinOS**.

## Arquitetura de Hardware e Stack
- **`crates/xerife-desktop` (Rust / `iced 0.13`):** interface nativa reativa (`wgpu` + fallback software `tiny-skia`), bandeja do SO e visor **Debug Realtime**.
- **`crates/xerife-core` (Rust):** `Engine`, `IndexStore` (Merge 3 vias), SQLite `WAL` (`state.db`), servidor WebDAV loopback (`axum` + `hyper`), `MultiMountManager` (`WinFsp` / `fuse3`), cache LRU `Previas`, cofre nativo (`DPAPI` / `libsecret` Secret Service) e gerador nativo de miniaturas.
- **`crates/xerife-debug` (Rust):** `TelemetryHub`, Ring Buffer (`10.000`), *Flight Recorder* (`200` eventos), `runtime.jsonl` + `errors.jsonl`, Panic Hooks e exportação `.zip` sanitizada.
- **`mtproto-daemon/` (Go `gotd/td`):** cliente MTProto unificado (`teledisco-mtproto` + `teledisco-cli`), leitura streaming multi-DC, clonagem direta, espelhamento protegido híbrido, fóruns/tópicos, download offline, integração `ffmpeg`/`ffprobe` e montagem arbitrária de canais/fóruns.
- **`tools/scripts/migrate_legacy.py`:** script Python estritamente opcional e offline para migrar bases herdadas de versões anteriores (`cache.db`, `messages_*.json`, `cloneplan_*.csv`).

## Compilação
O pipeline completo para Windows x64 (NSIS + Portátil `.zip`) e Linux Debian / ZorinOS (`.deb` + AppImage) está configurado em [`.github/workflows/build-release.yml`](.github/workflows/build-release.yml).

### Testes Go Locais
```bash
cd mtproto-daemon
go test ./...
```
