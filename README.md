# MauMauGram (TeleDisco + CloneChat)

Aplicação desktop e daemon CLI em **Rust + Go** (zero JavaScript, TypeScript, Node.js, Electron ou GramJS) para **Windows x64** e **Linux Debian / ZorinOS**.

---

## Sumário
1. [Arquitetura de Hardware e Stack](#arquitetura-de-hardware-e-stack)
2. [Manual de Compilação no GitHub Actions](#manual-de-compilação-no-github-actions)
3. [Manual de Uso — Windows x64](#manual-de-uso--windows-x64)
4. [Manual de Uso — Linux (Debian / ZorinOS)](#manual-de-uso--linux-debian--zorinos)
5. [Guia Rápido das Abas e Recursos](#guia-rápido-das-abas-e-recursos)
6. [Utilitário CLI e Ferramentas Auxiliares](#utilitário-cli-e-ferramentas-auxiliares)

---

## Arquitetura de Hardware e Stack
- **`crates/maumaugram-desktop` (Rust / `iced 0.13`, binário `MauMauGram`):** interface nativa reativa (`wgpu` + fallback software `tiny-skia`), bandeja do SO e visor **Debug Realtime**.
- **`crates/maumaugram-core` (Rust):** `Engine`, `IndexStore` (Merge 3 vias), SQLite `WAL` (`state.db`), servidor WebDAV loopback (`axum` + `hyper`), `MultiMountManager` (`WinFsp` / `fuse3`), cache LRU `Previas`, cofre nativo (`DPAPI` / `libsecret` Secret Service) e gerador nativo de miniaturas.
- **`crates/maumaugram-debug` (Rust):** `TelemetryHub`, Ring Buffer (`10.000`), *Flight Recorder* (`200` eventos), `runtime.jsonl` + `errors.jsonl`, Panic Hooks e exportação `.zip` sanitizada.
- **`mtproto-daemon/` (Go `gotd/td`):** cliente MTProto unificado (`teledisco-mtproto` + `teledisco-cli`), leitura streaming multi-DC, clonagem direta, espelhamento protegido híbrido, fóruns/tópicos, download offline, integração `ffmpeg`/`ffprobe` e montagem arbitrária de canais/fóruns.
- **`tools/scripts/migrate_legacy.py`:** script Python estritamente opcional e offline para migrar bases herdadas de versões anteriores (`cache.db`, `messages_*.json`, `cloneplan_*.csv`).

---

## Manual de Compilação no GitHub Actions

O pipeline completo está definido em [`.github/workflows/build-release.yml`](.github/workflows/build-release.yml) e gera os pacotes prontos de **Windows x64** e **Linux Debian / ZorinOS** sem precisar instalar Rust ou compiladores C/GTK localmente.

### 1. Pré-requisitos
- Conta no GitHub com este repositório enviado (ex.: `https://github.com/frrabelo/MM_TG`).
- Aba **Actions** habilitada nas configurações do repositório no GitHub.

### 2. Formas de disparar a compilação

#### Opção A — Automática via `git push` (recomendada)
Sempre que você enviar commits para `main` ou `master`, ou enviar uma tag iniciada por `v` (ex.: `v1.0.0`), o GitHub Actions inicia a compilação automaticamente:
```bash
git add -A
git commit -m "chore: build release"
git push origin main
```
Para disparar por tag de versão:
```bash
git tag v1.0.0
git push origin v1.0.0
```

#### Opção B — Manual pela interface web do GitHub (`workflow_dispatch`)
1. Abra o repositório no GitHub e clique na aba **Actions**.
2. No menu lateral esquerdo, selecione **MauMauGram Build & Release (Windows + Debian/ZorinOS)**.
3. Clique no botão **Run workflow**, escolha a branch (`main`) e clique em **Run workflow**.

#### Opção C — Automática via Pull Request
Abrir ou atualizar um Pull Request apontando para `main` ou `master` também executa toda a validação e geração dos artefatos de teste.

### 3. O que cada job do workflow executa
1. **`Go Tests & Vet (mtproto-daemon)` (`ubuntu-24.04`):** executa `go vet ./...` e `go test -v ./...` no módulo Go.
2. **`Build Windows x64 (Rust + Go + Vendor)` (`windows-latest`):**
   - Compila `mtproto-daemon\bin\teledisco-mtproto.exe` (subsystem GUI Windows, `CGO_ENABLED=0`) e `teledisco-cli.exe`.
   - Roda `cargo test --workspace` e `cargo build --release --workspace --target x86_64-pc-windows-msvc` gerando **`MauMauGram.exe`**.
   - Baixa o `rclone` oficial (`v1.69.1`) para `vendor\windows\rclone.exe`.
   - Monta e compacta o artefato **`MauMauGram-Windows-x64`** (`MauMauGram-Windows-x64-Portable.zip`) já com marcador `.portable` e arquivos de licença.
3. **`Build Linux Debian / ZorinOS (.deb + tar.gz)` (`ubuntu-24.04`):**
   - Instala as dependências nativas (`pkg-config`, `build-essential`, `libgtk-3-dev`, `libxkbcommon-dev`, `libx11-dev`, `libxcursor-dev`, `libxi-dev`, `libxrandr-dev`, `libfontconfig1-dev`, `libwayland-dev`, `libdbus-1-dev`, `libvulkan1`, `mesa-vulkan-drivers`, `fuse3`, `ffmpeg`, `dpkg-dev`, `curl`, `unzip`).
   - Compila `teledisco-mtproto` e `teledisco-cli` (`GOOS=linux GOARCH=amd64 CGO_ENABLED=0`).
   - Roda `cargo test --workspace` e `cargo build --release --workspace` gerando o binário `MauMauGram`.
   - Baixa o `rclone` oficial (`v1.69.1`) para `vendor/linux/rclone`.
   - Empacota o `.deb` via `packaging/linux/package-deb.sh` e publica o artefato **`MauMauGram-Debian-ZorinOS-amd64`** (`MauMauGram_1.0.0_amd64.deb`).

### 4. Como baixar os arquivos compilados
1. Na aba **Actions**, clique na execução concluída com status **Success** (ícone verde).
2. Role a página até a seção **Artifacts**.
3. Baixe o pacote desejado:
   - **`MauMauGram-Windows-x64`**: contém `MauMauGram-Windows-x64-Portable.zip` (com `MauMauGram.exe`).
   - **`MauMauGram-Debian-ZorinOS-amd64`**: contém `MauMauGram_1.0.0_amd64.deb`.

> **Nota sobre credenciais da API Telegram (`API ID` e `API Hash`):** por padrão, o workflow compila sem credenciais embutidas no binário (você informa o seu `API ID` e `API Hash` de <https://my.telegram.org> diretamente na tela de login, ficando salvo no cofre seguro do sistema). Caso deseje gerar binários já pré-configurados no CI, adicione `-X maumaugram/mtproto/internal/buildinfo.EmbeddedAPIID=...` e `-X maumaugram/mtproto/internal/buildinfo.EmbeddedHash=...` às flags de `go build` no workflow usando *GitHub Actions Secrets*.

### Testes locais (Go)
```bash
cd mtproto-daemon
go vet ./...
go test -v ./...
```

---

## Manual de Uso — Windows x64

### 1. Extração e arquivos do pacote
1. Baixe o artefato **`MauMauGram-Windows-x64`** no GitHub Actions e descompacte o `.zip` baixado.
2. Extraia **`MauMauGram-Windows-x64-Portable.zip`** para uma pasta definitiva de sua escolha (por exemplo, `C:\MauMauGram\`).
3. Confira se a pasta contém:
   - `MauMauGram.exe` (aplicação principal)
   - `teledisco-mtproto.exe` (daemon MTProto Go)
   - `teledisco-cli.exe` (ferramenta CLI auxiliar)
   - `vendor\rclone.exe`
   - `.portable` (habilita o armazenamento portátil ao lado do executável)
   - `LICENSE`, `LICENSE-winfsp.txt`, `THIRD-PARTY-NOTICES.md`

### 2. Driver de disco virtual e dependências recomendadas
- **WinFsp (recomendado):** para montar unidades de disco rápidas no Windows Explorer e trabalhar com arquivos maiores que 50 MB sem limitações do WebClient do Windows, instale o **WinFsp** em <https://winfsp.dev>.
  - *Sem o WinFsp instalado:* o MauMauGram detecta a ausência automaticamente e exibe um aviso na aba **Unidade & Montagens**, permitindo usar o fallback autenticado via `net use` / `WebClient` (limitado pelas restrições nativas de WebDAV do Windows).
- **FFmpeg / FFprobe (opcional):** caso utilize extração de miniaturas/duração em **Canais Protegidos**, deixe `ffmpeg.exe` e `ffprobe.exe` no `PATH` do Windows ou na subpasta `vendor\`.

### 3. Modo Portátil vs. Modo Perfil do Usuário
- **Modo Portátil (padrão do ZIP do CI):** enquanto o arquivo `.portable` estiver presente na mesma pasta de `MauMauGram.exe` (ou ao iniciar via terminal com `MauMauGram.exe --portable`, ou definindo a variável `TELEDISCO_PORTABLE_DIR`), todos os bancos, sessões cifradas, caches e logs serão gravados em `TeleDisco-dados\` dentro dessa pasta.
- **Modo Perfil Windows:** se você apagar o arquivo `.portable`, os dados passam a ser salvos em `%APPDATA%\MauMauGram\dados\`.

### 4. Primeira execução e login
1. Dê duplo clique em **`MauMauGram.exe`**.
   - Se o *Windows SmartScreen* exibir alerta por ser um binário recém-compilado sem certificado comercial, clique em **Mais informações** → **Executar assim mesmo**.
2. No cartão **Credenciais API (Cofre Seguro DPAPI / Secret Service)** na tela de login:
   - Acesse <https://my.telegram.org>, entre em *API development tools* e obtenha seu **API ID** e **API Hash** (32 caracteres hexadecimais). *(Opcionalmente, eles podem ser fornecidos antes via variáveis de ambiente `TELEDISCO_API_ID` e `TELEDISCO_API_HASH`.)*
   - Preencha **API ID** e **API Hash** e clique em **Inicializar Sessao Segura** — as credenciais serão cifradas via **Windows DPAPI** em `vault.enc`.
3. Escolha o método de autenticação:
   - **QR Code:** clique em **Gerar QR Code** e escaneie no celular em *Telegram → Configurações → Dispositivos → Conectar dispositivo*.
   - **Telefone (+DDD):** informe o número no formato internacional (ex.: `+55 11 98765-4321`), clique em **Enviar Codigo**, digite o código OTP e, se sua conta possuir verificação em duas etapas, informe a senha **2FA**.

---

## Manual de Uso — Linux (Debian / ZorinOS)

Testado para **Debian / Ubuntu / ZorinOS (`amd64`)**.

### 1. Instalação do pacote `.deb`
1. Baixe o artefato **`MauMauGram-Debian-ZorinOS-amd64`** no GitHub Actions e descompacte o `.zip` para extrair o arquivo `MauMauGram_1.0.0_amd64.deb`.
2. Abra o terminal na pasta onde está o `.deb` e instale via `apt` para resolver automaticamente todas as dependências (`fuse3`, `libfuse3-3`, `ffmpeg`, `libsqlite3-0`, `libsecret-1-0`, `libayatana-appindicator3-1`, `xdg-utils`):
   ```bash
   sudo apt update
   sudo apt install ./MauMauGram_1.0.0_amd64.deb
   ```
3. *(Opcional)* Caso apareça mensagem de driver gráfico ausente ou para melhor aceleração GPU (`wgpu`), garanta `libvulkan1` instalado (`sudo apt install libvulkan1`); sem Vulkan, a interface entra automaticamente em fallback software (`tiny-skia`).

### 2. Onde os arquivos são instalados no sistema
- Interface desktop: `/usr/bin/MauMauGram` (também aparece no menu do sistema como **MauMauGram (TeleDisco)**)
- CLI auxiliar: `/usr/bin/teledisco-cli`
- Daemon MTProto Go e `rclone` empacotado: `/usr/libexec/maumaugram/teledisco-mtproto` e `/usr/libexec/maumaugram/rclone`
- Atalho desktop e documentação: `/usr/share/applications/maumaugram.desktop` e `/usr/share/doc/maumaugram/`

### 3. Permissões FUSE3 e cofre de senhas (`Secret Service`)
- **FUSE3:** o pacote já instala `fuse3` e `libfuse3-3`. Caso deseje marcar a opção **`--allow-other no FUSE3`** nas opções do app (para permitir acesso de outros usuários locais ao ponto montado), edite `/etc/fuse.conf` como root e descomente `user_allow_other`.
- **Cofre nativo:** as credenciais e sessão MTProto ficam protegidas no **GNOME Keyring / Secret Service** (nativo no ZorinOS e Debian desktop) via `libsecret`/`oo7`.

### 4. Diretórios de dados no Linux (padrão XDG)
- **Configurações e cofre:** `~/.config/maumaugram`
- **Banco SQLite (`state.db`):** `~/.local/share/maumaugram`
- **Cache VFS e prévias:** `~/.cache/maumaugram` (miniaturas FreeDesktop em `~/.cache/thumbnails/normal/`)
- **Logs JSONL:** `~/.local/state/maumaugram/logs`
- **Pasta base de montagens:** `~/TeleDisco` (a unidade principal monta por padrão em `~/TeleDisco/TeleDisco`)
- **Modo portátil no Linux:** execute `MauMauGram --portable` ou defina `TELEDISCO_PORTABLE_DIR=/caminho/da/pasta` para concentrar tudo em `TeleDisco-dados/`.

### 5. Execução e login no Linux
1. Abra **MauMauGram (TeleDisco)** pelo menu de aplicativos do ZorinOS/Debian, ou execute `MauMauGram` no terminal.
2. No cartão **Credenciais API**, informe seu **API ID** e **API Hash** obtidos em <https://my.telegram.org> (ou exporte `TELEDISCO_API_ID` e `TELEDISCO_API_HASH` no ambiente) e clique em **Inicializar Sessao Segura**.
3. Autentique via **QR Code** ou **Telefone (+DDD)** (+ OTP / 2FA).

---

## Guia Rápido das Abas e Recursos

Após autenticar, a janela principal apresenta cinco abas na barra lateral:

- **`Unidade & Montagens`:**
  - **Montar Unidade Principal:** cria/localiza o canal privado `#teledisco-v1` e monta como disco virtual (`T:\` no Windows ou `~/TeleDisco/TeleDisco` no Linux instalado / `TeleDisco-dados/mounts/TeleDisco` no modo portátil), com botões **Abrir** e **Desmontar**.
  - **`+ Montar Canal ou Forum`:** permite escolher **qualquer Canal, Supergrupo ou Fórum** da sua conta (com opção de `Topic ID` específico ou `0` para o fórum inteiro), definir letra Windows (ex.: `M:`) ou pasta Linux (ex.: `~/TeleDisco/Canal`), optar entre **Somente Leitura (`RO`, padrão seguro)** ou **Leitura/Escrita (`RW`, respeitando sua permissão no chat)** e clicar em **Confirmar e Montar Agora**.
- **`Clonador (Menu)`:**
  - **Clonagem Direta:** copia mensagens/mídias (`file_id` / copy) entre chats ou para uma subpasta da unidade TeleDisco, com seleção de filtros `[0..9]` (*Tudo, Fotos, Texto, Docs, Stickers, GIFs, Áudios, Voz, Vídeos, Enquetes*), legenda personalizada, truncamento `1024`, extração de botões inline / `text_link` e dump JSON.
  - **Canais Protegidos:** espelhamento híbrido para contornar `CHAT_FORWARDS_RESTRICTED`, com *split* em streaming configurável (ex.: `1900` ou `2000` MiB), re-upload forçado, atualização de `FILE_REFERENCE` e extração de thumbnail/duração via `ffmpeg`.
  - **Foruns & Topicos:** clonagem usando links `https://t.me/c/<id>/<topic_id>` de origem e destino com checkpoint isolado por `(origem, topico_origem, destino, topico_destino)` no `state.db`.
  - **Baixar / Unidade TeleDisco:** baixa conteúdos filtrados para uma pasta local no Windows/Linux (com opção de renomeação sequencial `001_...`) ou envia diretamente para uma subpasta da unidade TeleDisco montada.
  - **Fila & Cadencia:** ajuste de cadência anti-ban (*Delay Usuário* / *Delay Bot*) e acompanhamento/cancelamento dos jobs persistidos em `state.db`.
- **`Sincronizar`:** resumo da sincronização `/Telegram` e mapeamento automático de pastas da unidade principal (`#teledisco-v1`) com Merge de 3 Vias entre máquinas Windows e Linux.
- **`Opcoes`:** configuração de auto-montagem ao conectar, início na bandeja, extração de miniaturas, `--allow-other` (Linux), limites de cache do `rclone` VFS (`1..500 GiB`) e Previas LRU (`1..50 GiB`), limpeza manual de prévias e **Desconectar Conta**.
- **`Debug Realtime`:** monitor de CPU/RAM (core Rust + daemon Go), filtros por nível (`TRACE` a `FATAL`), pesquisa por mensagem/`error_code`/`job_id`, pausa da tela, inspetor JSON forense ao clicar em qualquer evento, atalho para a pasta `logs/` e botão **Exportar .ZIP Sanitizado** (remove tokens, hashes e mascara números de telefone automaticamente).

---

## Utilitário CLI e Ferramentas Auxiliares

### Modo headless da aplicação principal
```bash
MauMauGram --headless
# ou combinado com modo portatil:
MauMauGram --headless --portable
```

### Comandos do `teledisco-cli`
- `teledisco-cli version` — exibe versão e commit compilado.
- `teledisco-cli parse-link --url "https://t.me/c/123456/78"` — analisa link de canal/tópico do Telegram em JSON.
- `teledisco-cli safe-name --name "Relatorio:Teste?.pdf"` — aplica o sanitizador multiplataforma (Windows/Linux).
- `teledisco-cli redact --text "Authorization: Bearer ..."` — testa a máscara de redação de credenciais e telefones.

### Script opcional de migração offline
Para importar históricos legados (`cache.db` ou `cloneplan_*.csv`) para o `state.db` do MauMauGram de forma pontual e offline:
```bash
python3 tools/scripts/migrate_legacy.py \
  --state-db /caminho/para/state.db \
  --source-chat-id -1001234567890 \
  --legacy-cache-db /caminho/para/cache.db
```
