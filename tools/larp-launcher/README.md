# LARP Launcher

Launcher para os pacotes **Native K&M** do LARP (a pasta `Larp` dos zips FULL/UPDATE dos releases de
[Thomas-Jefersson-Vaz/larp](https://github.com/Thomas-Jefersson-Vaz/larp/releases)).

Ele usa os arquivos que o pacote já tem, sem inventar outro jeito de iniciar o jogo:

| O que | Onde fica |
|---|---|
| Iniciar o jogo | `bin\launch.ps1` (o mesmo de `series-x.cmd` / `series-s.cmd`), com `-SeriesS` e `-Intro` quando marcados |
| Pasta do jogo | `game-dir.txt` |
| Quadros por segundo, orçamento de streaming | `options.ini` (só as linhas `frame_rate` e `stream_budget` mudam; os comentários ficam) |
| HDR10, MFGUnlocker | `user.env` (só as linhas `LARP_HDR` e `LARP_MFG_UNLOCKER`; o resto do arquivo fica como está) |
| Series X/S, vídeos de abertura | `launcher.ini`; com os vídeos desmarcados, `-skipToIIS` (o do jogo) e `LARP_STARTUP_VIDEO=0` em `user.env` (o `intro.mp4` do LARP), gravado ao salvar e a cada Jogar |
| Log ao vivo | `logs\play.log.err` enquanto o jogo roda, `logs\play.log` depois; erros do `launch.ps1` em `logs\launcher-run.txt` |

## Atualizações

A aba **Atualizações** lista os releases `*-kbm` do canal do pacote instalado (NVIDIA ou AMD, lido do `BUILD.txt`)
e avisa se a placa de vídeo é de outro fabricante. **Instalar**:

1. baixa o zip **UPDATE** do release para `Larp\.launcher-update\`;
2. confere o SHA-256 com o `digest` que o GitHub dá para o arquivo (sem digest, ou diferente: nada é instalado);
3. copia o `bin\larp.exe` atual para `bin\larp.exe.before-update.bak`;
4. extrai `Larp\...` por cima da pasta, **sem tocar** em `data\`, `cache\`, `logs\`, `game-dir.txt`, `options.ini`,
   `user.env`, `user.ps1`, `controls.ini` e `launcher.ini`.

O zip UPDATE não traz `bin\D3D12`, `bin\dlss` e `bin\fsr`: numa pasta sem `bin\D3D12` o launcher recusa e pede o zip FULL.
Não há telemetria; a única conexão é com a API e os downloads do GitHub, quando você procura ou instala uma atualização.

## Onde colocar

Ponha `larp-launcher.exe` **dentro da pasta `Larp`** (ao lado de `series-x.cmd`) ou na pasta que a contém: ele acha o pacote
sozinho. Em outro lugar, escolha a pasta na primeira vez (fica em `larp-launcher.json`, ao lado do exe).
Precisa do WebView2 (já vem no Windows 10/11 atualizado).

## Compilar

Só Rust (sem npm nem Tauri CLI: a interface em `ui\` é HTML/JS puro, embutido no exe), de dentro de
`tools\larp-launcher` (o launcher tem o próprio workspace e não faz parte do workspace do LARP):

```powershell
cargo test --release
cargo build --release
```

O exe sai em `target\release\larp-launcher.exe`.

## Licença

GPL-3.0-or-later. A ideia e a base (Tauri v2) vêm do [MiniXS Launcher](https://github.com/Androtim/MiniXS-Launcher),
também GPL-3.0-or-later; este é um launcher próprio, escrito para o `launch.ps1` e os releases deste projeto.
