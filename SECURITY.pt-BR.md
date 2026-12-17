English: [SECURITY.md](SECURITY.md)

# Segurança

O Soundcrate abre pastas cheias de arquivos de áudio que vieram de muitos
lugares. Então um arquivo que faz ele travar, ou uma falha que faz ele mexer
nos seus arquivos, é levado a sério.

## Versões com suporte

O Soundcrate 0.1.0 é uma versão de teste do CI e ainda não tem versão
lançada. As correções vão para a `main`.

## Como avisar

Não conte os detalhes numa issue pública. Abra uma [issue](https://github.com/muchhugo/soundcrate/issues/new)
dizendo só que achou um problema de segurança e em qual sistema (macOS, Windows
ou Linux), e a gente combina um jeito privado de conversar.

Ajuda muito saber:

- o commit ou a versão de teste que você usou e a versão do sistema;
- o que acontece e o que deveria acontecer;
- os passos para repetir, de preferência com um arquivo de teste pequeno em
  vez da sua biblioteca de verdade.

## O que conta como problema de segurança

- O Soundcrate gravar, mover ou apagar qualquer arquivo seu. Ele só lê.
- Um arquivo de áudio que faz o app fechar, travar, usar memória sem limite ou
  rodar código.
- Um nome de arquivo ou pasta (link simbólico, junction, caracteres estranhos)
  que faz o arrasto entregar para outro app um arquivo diferente do que aparece
  na lista.
- O app acessar a internet. Ele não faz nenhuma chamada de rede; só a
  compilação baixa o ONNX Runtime e os scripts do modelo baixam os pesos.
- Um arquivo na pasta do modelo que faz o app rodar código. Use só o download
  `Soundcrate-models` do CI deste repositório, ou arquivos que você mesmo
  exportou com `models/`.

## O que protege você hoje

- **Só leitura.** Abrir uma pasta lista os arquivos e lê cada um para tocar e
  para o modelo. Nada no código abre um sample para gravar.
- **Arquivos ocultos ficam de fora,** inclusive os `._` do macOS.
- **A leitura do áudio é feita em Rust** com symphonia, rubato e rodio. Um
  arquivo que não abre deve dar erro só para ele; se algum derrubar o app,
  avise.
- **Sem links nem tipos de arquivo.** A janela não registra esquema de URL nem
  tipo de arquivo, então nenhuma página ou arquivo consegue abrir o Soundcrate
  ou mandar dados para ele.
- **A compilação:** os jobs do GitHub Actions leem o repositório com
  `persist-credentials: false` e o workflow só tem permissão de leitura. As
  dependências do Rust estão travadas (`--locked`) e os pacotes do Python têm
  versão fixa.
- **Versão de teste do Mac:** assinatura ad-hoc, sem notarização. O macOS vai
  avisar quando você abrir.

## Limites conhecidos

- O arquivo do modelo ainda não é conferido por hash. A fase 1 vai levar um
  arquivo fixo e conferir antes de carregar.
- As versões de teste do Mac e do Windows não têm assinatura com certificado
  pago.
