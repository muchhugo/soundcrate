English: [CONTRIBUTING.md](CONTRIBUTING.md)

# Contribuir com o Soundcrate

Obrigado por querer ajudar. Este guia explica como o projeto é feito, como
compilar e como enviar uma mudança.

O Soundcrate está na fase 0: testes técnicos pequenos antes do app de verdade.
Muita coisa ainda vai mudar.

## Issues

- **Problema:** abra uma issue com o [modelo de problema](https://github.com/muchhugo/soundcrate/issues/new?template=bug.md). Conte o que você fez, o que esperava e o que aconteceu, com o sistema e a versão dele. Se for sobre arrastar para uma DAW, diga qual DAW e a versão.
- **Ideia:** abra uma issue com o [modelo de ideia](https://github.com/muchhugo/soundcrate/issues/new?template=feature_request.md).
- **Falha de segurança:** não conte os detalhes numa issue pública. Veja a [política de segurança](SECURITY.pt-BR.md).

Pode escrever em português, inglês ou espanhol.

## Como o projeto é feito

- **Motor em Rust** (`core/`): lê arquivos de áudio (WAV, AIFF, FLAC, MP3, OGG,
  M4A), converte a taxa de amostragem e roda o modelo CLAP pelo ONNX Runtime
  para tirar um vetor de cada som. Sons com vetores próximos soam parecidos.
  Ele não sabe nada de tela. `soundcrate embed` e `soundcrate similar` são a
  linha de comando dele.
- **Janela em GPUI** (`desktop/`): lista uma pasta, toca o sample no clique e
  arrasta para o Ableton Live, o FL Studio ou qualquer app que aceite arquivos.
  Ela usa o motor como biblioteca Rust.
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
  gera um `Soundcrate.app` universal em `build/`.
- **Windows:** Visual Studio Build Tools com "Desenvolvimento para desktop com C++".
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

O GitHub Actions roda os testes do motor no Mac, no Windows e no Linux, confere
formatação e lints, exporta o modelo de verdade e compara Rust com Python, e
compila e abre a janela nos três sistemas. As versões de teste da janela ficam
para baixar em cada execução.
