<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/soundcrate-logo-dark.svg">
    <img src="assets/brand/soundcrate-logo.svg" alt="Soundcrate" width="440">
  </picture>
</p>


Um navegador dos samples que já estão no seu computador, no estilo do Splice:
você aponta as pastas de samples e ele organiza por tipo (kick, caixa, loop,
one shot), tom, BPM e gênero, acha sons parecidos, toca no clique e deixa
arrastar direto pra DAW.

[Read in English](README.md)

## O que ele faz

- **Biblioteca**: quantas pastas de samples você quiser. O Soundcrate varre,
  fica de olho em arquivo novo, percebe arquivo que mudou de lugar e aguenta
  HD externo desconectado.
- **Lê os nomes**: instrumento, loop ou one shot, BPM, tom, gênero e pack pelo
  nome do arquivo e da pasta (`FBR_Kick_01.wav`, `Dark_Melody_140_Am.wav`), em
  inglês e português.
- **Escuta**: mede duração, BPM, tom, nota, volume e brilho, e com o modelo de
  IA transforma cada som num vetor.
- **Sons parecidos**: o botão ≈ lista os sons mais próximos da biblioteca. Dá
  pra buscar por frase ("kick seco e escuro", "loop de piano lofi") ou soltar
  qualquer áudio na janela pra achar sons parecidos com ele.
- **Sugere rótulos**: som sem nome que ajude ganha instrumento e gênero pelos
  vizinhos que já têm rótulo, marcado como sugestão com a confiança. Tudo dá
  pra corrigir, e a sua correção vale mais.
- **Navegar**: uma tela preto e branco no jeito do Splice, clara ou escura
  (ou seguindo o sistema), com barra lateral, lista de sons com uma onda curta
  em cada linha e botões de filtro em cima, cada um com o seu menu (tipo, BPM,
  tom e tons compatíveis, instrumento, gênero). O menu ⋯ de cada linha põe o
  som numa coleção, corrige tipo, instrumento e gênero e mostra o arquivo na
  pasta. Botões de voltar e avançar, favoritos, coleções, recentes e
  duplicados. No Mac, a barra de menus tem Sobre, Ajustes, as telas, tema,
  idioma e o player.
- **Packs**: cada primeira pasta da sua biblioteca vira um pack, mostrado numa
  grade com a capa. A capa é a imagem que veio com o pack (`cover.jpg`,
  `artwork.png`, uma imagem com o nome do pack ou uma numa pasta `Artwork`);
  pack sem capa ganha as iniciais numa cor lisa. Clicar no nome ou na capa
  do pack em qualquer linha abre a página dele, com os samples e filtros que
  contam só aquele pack.
- **Ouvir e arrastar**: toca no clique, com a forma de onda no player de
  baixo. Clique na onda pra pular pra aquele ponto, ajuste o volume do lado,
  ou arraste em cima da onda pra ficar só com o trecho, ou ligue "No projeto" pra ouvir e
  arrastar uma cópia no tom e BPM do seu projeto. Arraste qualquer linha, ou a
  cópia pronta, pro Ableton Live, FL Studio ou outra DAW.
- **Leve no computador**: a análise roda num ritmo leve por padrão (dá pra
  deixar rápida nos Ajustes), pausa na bateria e guarda uns 3 KB por sample no
  disco. Os seus samples ficam onde estão.
- **Privado**: tudo fica no seu computador. Sem conta. O app só usa a
  internet uma vez, pra baixar o modelo de IA, e confere cada arquivo.
- **Idiomas**: português, inglês e espanhol.

## Baixar

O Soundcrate roda no Mac com chip Apple (M1 ou mais novo) e no Windows 64 bits.
Cada versão sai na página de
[Releases](https://github.com/muchhugo/soundcrate/releases).

### Mac

1. Baixe o `Soundcrate-x.y.z-mac-apple-silicon.dmg` da versão mais recente.
2. Abra e arraste o **Soundcrate** pra pasta **Aplicativos** na janela que
   aparece.
3. Na primeira vez, o macOS diz que não consegue verificar o desenvolvedor,
   porque o app não é assinado com uma conta paga da Apple. Tente abrir uma vez
   e feche o aviso. Depois vá em **Ajustes do Sistema › Privacidade e
   Segurança**, role até o fim e clique em **Abrir Mesmo Assim**. Isso é uma
   vez por versão.

### Windows

1. Baixe o `Soundcrate-x.y.z-windows-x64-setup.exe` e dê dois cliques.
2. O instalador não é assinado, então o Windows pode mostrar a janela azul do
   SmartScreen. Clique em **Mais informações** e depois em **Executar assim
   mesmo**.
3. Ele instala só pro seu usuário, sem pedir senha de administrador, e coloca
   o Soundcrate no menu Iniciar.

### Primeira vez

Na primeira vez, o Soundcrate baixa o modelo de IA (uns 780 MB) e confere; a
barra de baixo mostra o progresso. Até terminar, tudo funciona, menos sons
parecidos, busca por frase e sugestão de rótulos. Depois adicione suas pastas
de samples e deixe analisar. Dá pra usar enquanto isso.

Pra tirar, arraste o Soundcrate de Aplicativos pro Lixo no Mac, ou desinstale
em **Configurações › Aplicativos** no Windows. O desinstalador do Windows pergunta
se deve apagar toda a pasta de dados padrão `%APPDATA%\Soundcrate`, incluindo
biblioteca, modelo baixado e cache das capas dos packs. Arquivos fora dessa pasta
não são apagados. A desinstalação silenciosa mantém os dados.

Compilando do código ou baixando do CI, o app não baixa o modelo. Descompacte o
`Soundcrate-models` de uma execução verde do CI (ou os arquivos do modelo de
uma release) e escolha essa pasta em **Ajustes**.

## Modelo

[`laion/larger_clap_music`](https://huggingface.co/laion/larger_clap_music),
um modelo CLAP treinado com música, sob a licença Apache-2.0. As partes de
áudio e de texto viram arquivos ONNX pelos scripts `models/export_clap.py` e
`models/export_clap_text.py`. O espectrograma fica dentro do modelo de áudio,
então o app só decodifica, reamostra e completa o tamanho.

## Organização

- `core/`: o motor em Rust: lê os áudios, analisa (BPM, tom, volume), lê os
  nomes, guarda a biblioteca em SQLite com busca, varre as pastas, roda o CLAP
  pelo ONNX Runtime, acha sons parecidos, sugere rótulos e muda tom e BPM.
  `soundcrate` é a linha de comando dele pra testes.
- `desktop/`: o app em GPUI.
- `models/`: scripts em Python que exportam o modelo e conferem o resultado
  do Rust. São só pra desenvolvimento; o app não precisa de Python.
- `assets/`: o ícone e o logo. `assets/brand/` tem os desenhos em SVG e
  `assets/icons/` os ícones do app, gerados por `scripts/make-icons.py`.
  `assets/fonts/` tem a fonte do app e `assets/ui/` os ícones da janela.
- `packaging/`: a janela da imagem de disco do Mac e o script do instalador do
  Windows, com as imagens feitas por `scripts/make-installer-art.py`.
- `scripts/mac-app.sh` e `scripts/mac-dmg.sh`: empacotam o app do Mac e põem
  numa imagem de disco.

## Compilar

```sh
cargo test -p soundcrate_core                    # motor
cargo run -p soundcrate-desktop -- ~/Samples     # app, já adicionando uma pasta
```

No Linux o app precisa dos pacotes de desenvolvimento do X11, Wayland, Vulkan,
fontconfig e ALSA (veja `.github/workflows/ci.yml`). Use `SOUNDCRATE_DATA`
pra deixar uma biblioteca de teste separada da sua.

## Contribuir

Veja o [CONTRIBUTING.pt-BR.md](CONTRIBUTING.pt-BR.md) para compilar, testar e
mandar uma mudança, e o [SECURITY.pt-BR.md](SECURITY.pt-BR.md) para avisar de
um problema de segurança. As regras do projeto estão em
[docs/engineering](docs/engineering/DEVELOPMENT-STANDARDS.md) (em inglês).

## Licença

MIT. O GPUI é Apache-2.0 e os pesos do CLAP são Apache-2.0. As letras do logo
são desenhadas a partir da fonte Unbounded, e a fonte do app, Soundcrate Sans,
é a IBM Plex Sans com outro nome; as duas são da SIL Open Font License 1.1.
