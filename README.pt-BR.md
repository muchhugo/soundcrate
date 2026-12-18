# Soundcrate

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
- **Navegar**: busca, filtros (tipo, instrumento, gênero, BPM, tom e tons
  compatíveis), favoritos, coleções, recentes e duplicados.
- **Ouvir e arrastar**: toca no clique, com a forma de onda. Selecione um
  pedaço da onda pra ficar só com o trecho, ou ligue "No projeto" pra ouvir e
  arrastar uma cópia no tom e BPM do seu projeto. Arraste qualquer linha, ou a
  cópia pronta, pro Ableton Live, FL Studio ou outra DAW.
- **Privado**: tudo fica no seu computador. Sem conta. O app só usa a
  internet uma vez, pra baixar o modelo de IA, e confere cada arquivo.
- **Idiomas**: português, inglês e espanhol.

## Situação

Versão 0.1.0, a primeira completa pra testar, está na página de
[Releases](https://github.com/muchhugo/soundcrate/releases). O CI também gera
o app pro Mac e pro Windows a cada mudança. O que ainda precisa de um computador de verdade pra confirmar está
em [docs/testing.md](docs/testing.md) (em inglês).

## Como testar

1. Abra [Releases](https://github.com/muchhugo/soundcrate/releases) e baixe
   o `-mac.zip` (Mac com chip M1 ou mais novo) ou o `-windows.zip`.
2. Descompacte. No Mac ele ainda não é notarizado, então rode isso uma vez no
   Terminal antes de abrir:
   `xattr -dr com.apple.quarantine Soundcrate.app`
3. Abra o Soundcrate. Na primeira vez ele baixa o modelo de IA (uns 780 MB)
   e confere; a barra de baixo mostra o progresso. Até terminar, tudo
   funciona, menos sons parecidos, busca por frase e sugestão de rótulos.
4. Adicione suas pastas de samples e deixe analisar. Dá pra usar enquanto isso.

Compilando do código ou baixando do CI, o app não baixa o modelo. Descompacte o
`Soundcrate-models` de uma execução verde do CI (ou os arquivos do modelo de
uma release) e escolha essa pasta em **Ajustes**.

## Contribuir

Veja o [CONTRIBUTING.pt-BR.md](CONTRIBUTING.pt-BR.md) para compilar, testar e
mandar uma mudança, e o [SECURITY.pt-BR.md](SECURITY.pt-BR.md) para avisar de
um problema de segurança. As regras do projeto estão em
[docs/engineering](docs/engineering/DEVELOPMENT-STANDARDS.md) (em inglês).

## Licença

MIT. O GPUI é Apache-2.0 e os pesos do CLAP são Apache-2.0.
