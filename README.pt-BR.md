# bellwise

[![ci](https://github.com/LeonardoPizzoquero/bellwise/actions/workflows/ci.yml/badge.svg)](https://github.com/LeonardoPizzoquero/bellwise/actions/workflows/ci.yml)

**Horário escolar em cerca de um minuto. Lê os arquivos do [FET](https://lalescu.ro/liviu/fet/) e do
[arquivo XHSTT](https://www.utwente.nl/en/eemcs/dmmp/hstt/). Escrito em Rust, para a linha de comando, Python e agentes de
IA.**

[English](README.md)

Uma grade tem regras obrigatórias (ninguém em dois lugares ao mesmo tempo) e opcionais (matemática em dias diferentes). O
FET para na primeira grade que cumpre as obrigatórias. O bellwise usa o minuto inteiro para quebrar menos regras opcionais.

```
$ bellwise solve escola.fet
Every mandatory rule is met.
Optional rules broken, by weight: 12.35.
  days between lessons: 12.35
Wrote escola-timetable.fet after 60 s.
```

Abra o resultado no FET e gere: o FET mostra a grade, confere e exporta para HTML ou CSV.

## Resultados

Cada conjunto de teste foi aberto **uma vez**, com o programa congelado e a meta escrita antes. Todos os programas tiveram as
mesmas 6 linhas de execução do mesmo computador (Ryzen 5 3500X), e o bellwise teve 60 segundos por escola. A contagem não é
nossa: vem do próprio rival ou do avaliador oficial do arquivo.

**Contra o FET 7.14.1**, em 20 dos exemplos que vêm com ele. O FET pôde tentar de novo durante 60 segundos, e vale a melhor
tentativa.

| 20 escolas | |
|---|---|
| o bellwise quebrou menos regras opcionais | **5** |
| o mesmo número | 11 |
| só o FET teve uma grade aceita | 1 |
| nenhum dos dois teve | 3 |

As maiores diferenças: 12,35 contra 125,4 e 6,75 contra 37,77.

**Contra o [KHE](http://jeffreykingston.id.au/khe/)**, em 24 problemas do arquivo, a maioria de escolas reais. O KHE teve até
10 minutos.

| 24 problemas | bellwise | KHE |
|---|---|---|
| grade melhor | **19** | 2 |
| todas as regras obrigatórias cumpridas | **19** | 13 |
| sem resposta | 0 | 5 |

Nos 19 problemas que o KHE terminou: 14 vitórias, 2 derrotas e 3 empates.

**A versão 0.1.0**, nas mesmas 44 escolas: 6 melhores, 12 iguais e nenhuma pior contra o FET, com 2 que nenhum dos dois
resolveu; 19 vitórias, 2 derrotas e 3 empates contra o KHE, com todas as regras obrigatórias cumpridas em 20. As correções
foram feitas depois de conhecer essas escolas, então as tabelas acima são a comparação justa.

### Limites

- **Escolas muito apertadas podem ficar sem grade válida.** O resultado diz quais regras foram quebradas. Mais segundos ou outro
  `--seed` podem ajudar.
- **Nem toda regra do FET é conhecida.** Dos 267 exemplos do FET, 209 ficaram fora do teste: eram pequenos demais, não tinham
  regra opcional ou tinham regras que o bellwise não lê. `bellwise info` lista as regras do seu arquivo que ele não conhece, e
  o resultado repete a lista.
- **Ele não bate os recordes.** As melhores grades conhecidas do arquivo levaram horas ou dias, e a maioria é melhor que estas.
- O resultado muda de uma execução para outra, porque a busca depende do relógio.
- Semanas de até 256 horários.

## Instalar

```bash
pip install bellwise            # Python 3.11 ou mais novo; traz o comando também
```

Os programas sem Python estão na [página de versões](https://github.com/LeonardoPizzoquero/bellwise/releases). Com Rust:
`cargo install --git https://github.com/LeonardoPizzoquero/bellwise`.

## Usar

```bash
bellwise info escola.fet                             # o tamanho e as regras que o bellwise não conhece
bellwise solve escola.fet -o resultado.fet -s 120    # dois minutos
bellwise check arquivo.xml                           # o que quebram as grades guardadas num arquivo XHSTT
```

`--json` imprime o resultado e todas as aulas em JSON. O código de saída é 0 se todas as regras obrigatórias são cumpridas e 1
se não.

```python
import bellwise

timetable = bellwise.solve("escola.fet", seconds=60)
timetable.is_valid  # todas as regras obrigatórias foram cumpridas
timetable.cost.optional  # o que o FET chama de soft conflicts
for lesson in timetable.lessons:
    print(lesson.event, lesson.time, lesson.resources)
timetable.save("resultado.fet")
```

Em Rust: [`bellwise::solve`](src/lib.rs).

### Com agentes de IA

```bash
pip install "bellwise[mcp]"
claude mcp add bellwise -- bellwise mcp
```

As ferramentas `describe_school` e `solve_timetable` trabalham com arquivos. Há também o [`llms.txt`](llms.txt) e uma
[skill](skills/bellwise/SKILL.md).

## Como funciona

1. **Um começo guloso** põe primeiro as aulas com menos opções.
2. **Têmpera simulada.** Milhões de mudanças pequenas: outro horário, uma troca, uma cadeia de trocas, dois trechos do dia que
   mudam de lugar. No começo aceita grades piores, e cada vez menos depois. Só refaz a conta do que mudou. Seis buscas rodam com
   ajustes diferentes: competem por um quinto do tempo e depois seguem perto da vencedora.
3. **Conserto**, se ainda há regra obrigatória quebrada. As aulas em conflito saem da grade e voltam uma por uma, e cada uma
   empurra as que não podem conviver com ela. Uma memória de quem empurrou quem evita andar em círculos, uma ideia do trabalho de
   Tomáš Müller com [horários de universidades](https://www.unitime.org).
4. **Polimento.** O resto do tempo vai para as regras opcionais.

## Reproduzir

```bash
python benchmarks/fet.py caminho/do/fet-cl caminho/dos/exemplos
```

O script roda os dois programas em exemplos do FET e deixa o FET contar. Os arquivos XHSTT estão no
[site do arquivo](https://www.utwente.nl/en/eemcs/dmmp/hstt/archives/XHSTT-2014/).

## Licença

[MIT](LICENSE). O bellwise não tem código do FET nem do KHE.
