English: [CONTRIBUTING.md](CONTRIBUTING.md)

# Contribuir com o Soundcrate

Obrigado por querer ajudar. Este guia explica como o projeto é feito, como
compilar e como enviar uma mudança.

O Soundcrate está na 0.1.0, a primeira versão completa pra testar. Muita coisa
ainda vai mudar.

O CI gera o app no Mac, no Windows e no Linux a cada mudança. O que ainda
precisa de um computador de verdade pra confirmar está em
[docs/testing.md](docs/testing.md) (em inglês). Os resultados da fase 0, que
escolheram as ferramentas, estão em [docs/phase0.md](docs/phase0.md).

## Issues

- **Problema:** abra uma issue com o [modelo de problema](https://github.com/muchhugo/soundcrate/issues/new?template=bug.md). Conte o que você fez, o que esperava e o que aconteceu, com o sistema e a versão dele. Se for sobre arrastar para uma DAW, diga qual DAW e a versão.
- **Ideia:** abra uma issue com o [modelo de ideia](https://github.com/muchhugo/soundcrate/issues/new?template=feature_request.md).
- **Falha de segurança:** não conte os detalhes numa issue pública. Veja a [política de segurança](SECURITY.pt-BR.md).

Pode escrever em português, inglês ou espanhol.

## Como o projeto é feito

- **Motor em Rust** (`core/`): lê arquivos de áudio (WAV, AIFF, FLAC, MP3, OGG,
  M4A), mede BPM, tom e volume, lê instrumento, BPM e tom pelo nome do
  arquivo, guarda a biblioteca em SQLite com busca, varre e acompanha as
  pastas e roda o modelo CLAP pelo ONNX Runtime para tirar um vetor de cada
  som. Sons com vetores próximos soam parecidos, e é isso que move os sons
  parecidos, a busca por frase e a sugestão de rótulos. Ele também muda tom e
  BPM para a cópia no tom do projeto. Não sabe nada de tela. `soundcrate embed`,
  `similar`, `text` e `search` são a linha de comando dele pra testes.
- **App em GPUI** (`desktop/`): a biblioteca com busca e filtros, o player com
  a forma de onda, sons parecidos, coleções e favoritos, os ajustes, o
  download do modelo na primeira vez e o arrasto para o Ableton Live, o FL
  Studio ou qualquer app que aceite arquivos. O texto dele está em português,
  inglês e espanhol. Ele usa o motor como biblioteca Rust.
- **Scripts do modelo em Python** (`models/`): exportam o
  `laion/larger_clap_music` para ONNX e conferem se o Rust dá os mesmos vetores
  que o original. Servem só para desenvolvimento; o app nunca roda Python.

As palavras que o código usa estão no [glossário](docs/engineering/DOMAIN-GLOSSARY.md),
e as regras completas nos [padrões de desenvolvimento](docs/engineering/DEVELOPMENT-STANDARDS.md)
(em inglês).

## Compilar

Precisa de Rust estável 1.100 ou mais novo (`rustup`).

### Motor (qualquer sistema)

```bash
cargo test -p soundcrate_core
```

A compilação baixa o ONNX Runtime. Para usar um que você já tem, compile com
`--no-default-features --features ort-dynamic` e aponte `ORT_DYLIB_PATH` para o
seu `libonnxruntime`.

### Janela

```bash
cargo run -p soundcrate-desktop -- ~/Samples
```

- **Mac:** as ferramentas de linha de comando do Xcode. `scripts/mac-app.sh`
  gera o `Soundcrate.app` para Mac com chip Apple em `build/`, e
  `scripts/mac-dmg.sh` põe ele numa imagem de disco (`pip install dmgbuild`
  pra ter a janela arrumada).
- **Windows:** Visual Studio Build Tools com "Desenvolvimento para desktop com C++".
  O instalador é feito com o [Inno Setup 6](https://jrsoftware.org/isinfo.php)
  a partir de `packaging/windows/soundcrate.iss`; veja `.github/workflows/ci.yml`.

`cargo run -p soundcrate-desktop -- --check-text` confere se o app consegue
mostrar texto e sai com 1 se não consegue. As cores ficam em
`desktop/src/theme.rs` e vêm do logo: cores chapadas, sem degradê.
- **Linux** (nomes do Ubuntu e do Debian):
  ```bash
  sudo apt install libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libx11-xcb-dev \
    libwayland-dev libvulkan-dev libfontconfig1-dev libfreetype-dev libasound2-dev
  ```

### Modelo

Precisa de Python 3.13. A exportação baixa os pesos do modelo inteiro do Hugging Face
e grava um arquivo ONNX de 280 MB.

```bash
python -m venv .venv && . .venv/bin/activate
pip install torch==2.16.0 --index-url https://download.pytorch.org/whl/cpu
pip install -r models/requirements.txt
python models/export_clap.py --out build/clap_audio.onnx
cargo run --release -p soundcrate_core --bin soundcrate -- embed --model build/clap_audio.onnx ~/Samples/kick.wav
```

## Antes de abrir um pull request

1. Se a mudança for grande, abra uma issue antes para combinarmos o caminho.
2. Rode estes comandos e deixe tudo passando:
   ```bash
   cargo fmt --all --check
   cargo clippy --locked --workspace --all-targets -- -D warnings
   cargo test --locked -p soundcrate_core
   cargo test --locked -p soundcrate-desktop
   ```
3. O Soundcrate só lê os seus samples. Nenhuma mudança pode gravar, mover ou
   apagar esses arquivos.
4. Se mudar a exportação do modelo ou o caminho do áudio, o job `clap` do CI
   precisa continuar mostrando Rust e Python com os mesmos vetores.
5. Mudança na janela: abra o app e teste. Diga em qual sistema, e em qual DAW
   se testou o arrasto.
6. Use [Conventional Commits](https://www.conventionalcommits.org/), uma mudança
   por commit. Exemplo: `feat(core): ler arquivos AIFF`.
7. No pull request, conte o que muda para quem usa o app e onde você testou.
8. Texto novo na janela vai em `desktop/src/i18n.rs`, nos três idiomas.

O GitHub Actions roda os testes do motor no Mac, no Windows e no Linux, confere
formatação e lints, exporta o modelo de verdade e compara Rust com Python, roda
o app com o modelo de verdade numa pasta de sons de teste, e compila e abre a
janela nos três sistemas. As versões de teste do app ficam para baixar em cada
execução. As releases só saem pelo workflow Release
(`.github/workflows/release.yml`), que quem mantém o projeto dispara.
