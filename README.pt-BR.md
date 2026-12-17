# Soundcrate

Um navegador dos samples que já estão no seu computador, no estilo do Splice:
você aponta as pastas de samples e ele organiza por tipo (kick, snare, loop, one
shot), tom, BPM e gênero, acha sons parecidos, toca no clique e deixa arrastar
direto pra DAW.

[Read in English](README.md)

## Situação

Fase 0: três testes técnicos pequenos antes de construir o app.

1. **Janela, prévia e arrastar** (`desktop/`): uma janela GPUI lista uma pasta,
   toca o sample no clique e arrasta pro Ableton Live e pro FL Studio no Mac e
   no Windows.
2. **CLAP em Rust** (`core/`, `models/`): o modelo de áudio CLAP exportado pra
   ONNX e rodando em Rust dá os mesmos vetores que o original em Python, e
   quanto tempo leva por arquivo.
3. **Licença do modelo**: o `laion/larger_clap_music` é Apache-2.0, então pode
   ir junto num app gratuito.

O CI `Phase 0` roda os três no macOS, Windows e Linux e guarda as versões de
teste da janela pra baixar. Os resultados até agora estão em
[docs/phase0.md](docs/phase0.md) (em inglês).

## Contribuir

Veja o [CONTRIBUTING.pt-BR.md](CONTRIBUTING.pt-BR.md) para compilar, testar e
mandar uma mudança, e o [SECURITY.pt-BR.md](SECURITY.pt-BR.md) para avisar de
um problema de segurança. As regras do projeto estão em
[docs/engineering](docs/engineering/DEVELOPMENT-STANDARDS.md) (em inglês).

## Licença

MIT.
