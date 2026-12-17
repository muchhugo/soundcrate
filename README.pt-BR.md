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
- **Privado**: tudo fica no seu computador. Sem conta e sem internet.
- **Idiomas**: português, inglês e espanhol.

## Situação

Versão 0.1.0, a primeira completa pra testar. O CI gera o app pro Mac e pro
Windows a cada mudança e guarda os arquivos do modelo como um download
separado. O que ainda precisa de um computador de verdade pra confirmar está
em [docs/testing.md](docs/testing.md) (em inglês).

## Como testar

1. No GitHub, abra **Actions**, a última execução verde do **CI**, e baixe
   `Soundcrate-macOS` (Mac com chip M1 ou mais novo) ou `Soundcrate-Windows`,
   e também `Soundcrate-models`.
2. Descompacte o app. No Mac ele ainda não é notarizado, então rode isso uma
   vez no Terminal antes de abrir:
   `xattr -dr com.apple.quarantine Soundcrate.app`
3. Descompacte o `Soundcrate-models` onde quiser, abra **Ajustes** no
   Soundcrate e escolha essa pasta em Modelo de IA. Sem ele tudo funciona,
   menos sons parecidos, busca por frase e sugestão de rótulos.
4. Adicione suas pastas de samples e deixe analisar. Dá pra usar enquanto isso.

## Contribuir

Veja o [CONTRIBUTING.pt-BR.md](CONTRIBUTING.pt-BR.md) para compilar, testar e
mandar uma mudança, e o [SECURITY.pt-BR.md](SECURITY.pt-BR.md) para avisar de
um problema de segurança. As regras do projeto estão em
[docs/engineering](docs/engineering/DEVELOPMENT-STANDARDS.md) (em inglês).

## Licença

MIT. O GPUI é Apache-2.0 e os pesos do CLAP são Apache-2.0.
