# Использование диска и план очистки

Замер 16 октября 2026, Claude Code (сессия очистки диска). Единицы: ГиБ = 2^30 байт, так же их показывает Проводник Windows («ГБ»). Все размеры здесь логические (сумма длин файлов); после дедупликации жёсткими ссылками логический размер перестаёт совпадать с занятым местом, и тогда реальный выигрыш надо смотреть по свободному месту на диске C:.

**Шаги 1–3 одобрены владельцем 16.10 и выполнены; итог в разделе 0.** Разделы 1–6 описывают замер, сделанный до очистки. Шаги 4 и 5 владелец не одобрил, они не выполнялись.

## 0. Выполнено 16.10 (после одобрения владельца)

К моменту одобрения (около 13:30) состав сессий изменился. Поэтому перед удалением я проверил его заново, а не действовал по таблице раздела 3:
- в `magical-cray-9a9c70` и `race-rules-f55c64` уже **работали** новые сессии («Port the original AI respawn», «Fix the five grid-soak findings»). Их `target/` **не тронут**, хотя они были в одобренном списке;
- worktree `kind-brahmagupta-b1272e` и `tick-performance-e9334e` к этому времени уже убрал координатор;
- простаивал только `second-circuit-03a7ea`.

| Действие | Освобождено, ГиБ | Проверка |
|---|---:|---|
| Удалён `.claude/worktrees/second-circuit-03a7ea/target` | 0,03 | — |
| Удалён `target/debug` основной копии. Запущенные сборки шли с `--release`, а `target/debug` последний раз менялся 15.10 в 05:12 | 16,48 | `target/release/grid-app.exe` до и после один и тот же: SHA-256 `BF771586F78E902D83093ABD475D5E023EAF575FA6B0E531C47B8D268D582191` (координатор пересобрал его после утреннего замера) |
| Дедупликация `local/behavior`: `tools/dedup_hardlinks.py --apply` (файлы от 64 КиБ, 86 минут) | **63,04** | связано 101 968 файлов, ошибок 0; файлов до и после по 508 796; оставшихся `.dedup-tmp` нет; выборка из 2000 случайных связанных путей сверена с MD5 из таблицы до дедупликации, расхождений 0; уникальное хранение `local/behavior` 15,41 ГиБ при логических 78,46 |
| **Итого освобождено этой сессией** | **79,55** | |

Свободное место на C: было 79,6 ГиБ (утренний замер), стало 164,9 ГиБ. На эту разницу повлияли и другие сессии: семь сессий одновременно собирали проект, а координатор удалял worktree. Поэтому вклад очистки измерен точнее по самим папкам, а не по диску. Отчёт по связанным файлам: `local/disk/dedup-behavior-applied-20261016.tsv`.

Осталось как было:
- `target/` работающих сессий;
- около 5 ГиБ дубликатов мельче 64 КиБ (они не связаны);
- непроцитированные прогоны (шаг 4) и копии Ghidra (шаг 5).

Важно для всех сессий: связанные файлы общие. **Не редактируйте захваты на месте**, иначе изменятся все связанные пути. Новые прогоны, как и раньше, пишутся в новые папки. Удалять отдельный путь безопасно.

## 1. Сводка

| Что | ГиБ | Класс |
|---|---:|---|
| `local/` всего | 86,23 | |
| — `local/behavior/` (4488 записей, 509 тыс. файлов; из них 76 ГиБ это `.bin`) | 78,46 | доказательства, сильно дублированы |
| — остальной `local/` | 7,77 | доказательства и инструменты |
| `target/` основной копии | 22,10 | пересобираемое |
| — `target/debug` | 16,48 | пересобираемое |
| — `target/release` (тут лежит играбельный `grid-app.exe`) | 5,62 | оставить |
| `.claude/worktrees/*` всего | 62,51 | |
| — из них `target/` в worktree | 60,09 | пересобираемое |
| исходники, `.git`, docs, tools | 0,03 | |
| **Итого папка проекта** | **≈170,9** | |

Свободно на C: 79,6 ГиБ (из 931).

Инструменты замера (написаны в этой сессии, работают только на чтение):
- `tools/disk_report.ps1` — обзор или таблица по дочерним папкам (`-Children <dir> -Tsv <file>`). Перечисляет файлы через .NET; `du` из Git Bash на этой машине зависал больше чем на 10 минут.
- `tools/classify_behavior_captures.py` — делит записи `local/behavior` на процитированные и непроцитированные (подробно в разделе 4).
- `tools/dedup_hardlinks.py` — ищет байт-в-байт одинаковые файлы. По умолчанию это пробный прогон; с `--apply` заменяет копии жёсткими ссылками (раздел 5).

Таблицы замера (приватные, в игнорируемом `local/disk/`): `local-sizes-20261016.tsv`, `behavior-sizes-20261016.tsv`, `behavior-classified-20261016.tsv`, `worktree-sizes-20261016.tsv`, `target-sizes-20261016.tsv`, `candidates-B-uncited-siblings-20261016.tsv`, `dedup-behavior-20261016.tsv`.

## 2. OneDrive

Что видно (наблюдения):
- Папка «Документы» перенаправлена в OneDrive (Known Folder Move, ключ `KfmFoldersProtectedNow=3584`, папка `C:\Users\debros\OneDrive\Документы`). Учётная запись личная, клиент 26.183.0920.0005.
- `OneDrive.exe` (клиент синхронизации файлов) не запущен. В автозагрузке он отключён: `StartupApproved\Run\OneDrive = 03`. Последний журнал синхронизации файлов `logs\Personal\SyncEngine-*.odl` датирован **19 ноября 2025**.
- У папки `Reassembly` и всех проверенных файлов в ней нет облачных атрибутов. Файлы, которые OneDrive обслуживает, выглядят иначе: например, `a.cpp` в корне «Документов» имеет атрибуты `0x401620` (ReparsePoint + Offline + RecallOnDataAccess), а у `Reassembly` только `0x10`. Папка создана 6 октября 2026, то есть уже после остановки клиента.
- **Вывод:** проект сейчас не выгружается в облако. Но он лежит внутри папки, которую OneDrive считает своей. Если клиент OneDrive снова запустить (вручную, обновлением или из Office), он начнёт сканировать и выгружать примерно 170 ГиБ, сотни тысяч мелких файлов и постоянно меняющиеся `target/`.
- Отдельно: процесс `OneDrive.Sync.Service.exe` (PID 8360, запущен 16.10 в 03:45) работает. С момента запуска он прочитал 523 ГиБ и записал 20 ГиБ; в момент замера читал около 249 МБ/с. Он же пишет журналы `logs\ListSync\Local\NucleusLocal-*.odl`: 4927 файлов, 4,5 ГиБ в `%LOCALAPPDATA%\Microsoft\OneDrive\logs`. **Что именно он читает, не установлено**: файловые журналы не изменились, атрибуты проекта не тронуты. Связь с этой папкой не доказана.

Рекомендации (по убыванию надёжности):
1. **Перенести проект из OneDrive**, например в `C:\Dev\Reassembly`. Это единственный надёжный способ: у личного OneDrive нет исключения отдельной подпапки внутри резервируемых «Документов». Снятие галочки в «Выбрать папки» удаляет локальную копию, поэтому для этого проекта этот вариант не годится. Перенос делается, когда ни одна сессия не работает. После переноса нужны `git worktree repair` (в том числе для worktree Codex `C:\Users\debros\.codex\worktrees\grid-graphics\Reassembly`: его файл `.git` указывает на `.git/worktrees` основной копии) и смена рабочей папки сессий. Ярлыки `launchers/Play GRID *.cmd` используют относительные пути (`%~dp0`), их менять не нужно.
2. Если переносить не хочется: не запускать клиент OneDrive, пока проект внутри. Вынести тяжёлое за пределы OneDrive (раздел 7.1: `build-dir` cargo, а `local/` позже можно перенести через junction). Junction внутри OneDrive клиент синхронизации не обходит, но решение хрупкое; это вариант второго выбора.
3. Если `OneDrive.Sync.Service` и дальше будет нагружать диск, это решение владельца (настройки OneDrive). Я его не трогал: это изменение системных и учётных настроек.

## 3. Worktree и их сессии

Состояние на 16.10 около 06:00 (`git worktree list` и список сессий приложения):

| Worktree | Сессия (не в архиве) | Статус | `target/`, ГиБ | Решение |
|---|---|---|---:|---|
| `ai-mistakes-research-155035` | Build a headless chaos soak harness | **работает** | 11,93 | не трогать |
| `visual-damage-e76524` | Input abstraction and gamepad support | **работает** | 8,76 | не трогать |
| `second-circuit-ff31ab` | Make physics CPU-independent | **работает** (по заметке координатора) | 5,44 | не трогать |
| `magical-cray-9a9c70` | Contain per-car tick failures | простаивает | 21,44 | очистить `target/` |
| `race-rules-f55c64` | Research other platforms and input methods | простаивает | 4,55 | очистить `target/` |
| `kind-brahmagupta-b1272e` | Remove the ±1000 m damage domain | простаивает | 4,08 | очистить `target/` |
| `tick-performance-e9334e` | Audit runtime hard limits | простаивает | 3,86 | очистить `target/` |
| `second-circuit-03a7ea` | только архивные сессии | архив | 0,03 | очистить `target/`; сам worktree содержит 7 незакоммиченных изменений (см. ниже) |
| `C:\Users\debros\.codex\worktrees\grid-graphics` | Codex, графика | — | — | **не трогать** (вне проекта) |

Сами worktree простаивающих сессий остаются: сессию могут продолжить. Удаляется только пересобираемый `target/`, и при продолжении работы он соберётся заново. В `second-circuit-03a7ea` есть незакоммиченные правки (`grid-opponent-race.rs`, `entity_geometry.rs`, `lap_progress.rs`, `lib.rs`, `source_vehicle*.rs`, новый `route.rs`), а его HEAD уже влит в `main`. Удалять этот worktree целиком без отдельного решения нельзя. Если владелец захочет его убрать, сначала нужно сохранить `git diff` в `local/` (там всего 0,04 ГиБ).

## 4. `local/behavior` (78,46 ГиБ)

Что внутри: папки прогонов зондов (`*-debug-*`/`*-release-*`, `*-draft-NN`, `*-final-NN`, `*-fNNN-regression-NN`). В каждой лежат сырые дампы `.bin`/`.input`/`.expected`, снятые с оригинальной игры и с порта, и маленький итог `validation.json`. Кроме того, там 379 исполняемых файлов зондов (`*-probe.exe/.obj/.pdb`, всего около 0,03 ГиБ, многие из них процитированы) и 480 папок вида `20261006T…Z` с выводом Ghidra (около 0 ГиБ).

Классификация (`tools/classify_behavior_captures.py`). Корпус ссылок: `PROJECT_LOG.md`, `AGENTS.md`, `docs/`, `tools/` основной копии, всех 8 worktree и графической копии Codex, плюс заметки в общей папке сессий. Списки в фигурных скобках вроде `{debug,release}` раскрываются, шаблоны `*` сопоставляются.

| Класс | Записей | ГиБ | Смысл |
|---|---:|---:|---|
| процитированы | 2511 | 56,05 | имя встречается в записях; из них 1009 записей (46,75 ГиБ) процитированы **только через внутренний файл**, почти всегда `validation.json` |
| не процитированы, но процитирован прогон той же серии | 387 | 21,19 | черновики (`draft`, 11,59 ГиБ), вытесненные `final-01` при процитированном `final-02` (6,72 ГиБ) и номерные прогоны без суффикса (2,88 ГиБ). Ни одна из этих папок не менялась после 14.10 |
| не процитирована ни одна запись серии | 1590 | 1,22 | неизвестное; по умолчанию оставить |

Дубликаты. Файлы debug/release/native одного прогона и повторные прогоны (`final-01`/`final-02`, `fNNN-regression`) байт-в-байт одинаковы, и зонды это специально проверяют. Хеширование всех файлов от 4 КБ, у которых есть «близнец» по размеру (MD5, 337 999 файлов, 77,98 ГиБ, 34 минуты; таблица `local/disk/dedup-behavior-20261016.tsv`), показало: в них всего 71 581 различная версия содержимого. **68,16 ГиБ из 77,98 (87 %) — точные копии**; 27,33 ГиБ из них совпадают между разными папками, остальное повторяется внутри одной папки.

Следствие для шага 4. Непроцитированные прогоны почти целиком совпадают с процитированными: из 21,10 ГиБ их файлов после дедупликации удаление освободит лишь **0,97 ГиБ**. Значит, дедупликация даёт почти весь выигрыш без удаления каких-либо доказательств, а удаление непроцитированного становится малоценным.

## 5. Остальной `local/` (7,77 ГиБ)

| Папка | ГиБ | Что | Решение |
|---|---:|---|---|
| `reference-race/load-20261006-0128` | 1,79 | журнал Process Monitor `.pml` 1,28 ГиБ + `.csv` 0,49 ГиБ; процитирован 23 раза | оставить |
| `phase1` | 1,50 | `startup.pml` 0,89 ГиБ + CSV; процитирован | оставить |
| `tools` | 0,78 | установленные инструменты (`ghidra.zip` 0,53 ГиБ) | оставить |
| 7 копий Ghidra-проекта `grid-unpacked.rep` по 238 МБ: `phase3/ghidra-project` (основной), копии в `tyre-smoke/kickup-driver/ghidra-copy`, `prop-pool`, `platforms-input`, `ground-effects/skidmarks/ghidra-copy`, `dynamic-props`, `driving-assists` | 1,63 | копии делались, когда основной проект был заблокирован другой сессией; результаты декомпиляции лежат отдельно | 6 копий можно удалить (**1,40 ГиБ**), основной `phase3` оставить |
| `phase0/dumps/grid.exe_261006_001718.dmp` | 0,37 | дамп процесса | оставить |
| приватные файлы ярлыков: `body-contact-directions.bin`, `body-impact-parameters.bin`, `deformation-parameters.bin`, `ai-driver-characteristics.tsv`, `compatibility/grid-unpacked.exe` | мало | нужны для игры | **не трогать** |

Сжатие NTFS как вариант без удаления проверено на копии (`compact /exe:lzx`, 3 дампа `carried-geometry-regression`): **1,3 : 1** (zip даёт 0,69). Дампы `.bin` состоят из чисел с плавающей точкой и сжимаются плохо, поэтому сжатие здесь проигрывает дедупликации.

## 6. План очистки (на одобрение владельца)

| Шаг | Что | ГиБ | Риск | Обратимость |
|---|---|---:|---|---|
| 1 | Удалить `target/` простаивающих и архивных worktree: `magical-cray-9a9c70`, `race-rules-f55c64`, `kind-brahmagupta-b1272e`, `tick-performance-e9334e`, `second-circuit-03a7ea` | **33,96** | низкий: всё пересобирается; при возобновлении сессии первая сборка займёт несколько минут. Прямо перед удалением статус сессии и отсутствие процессов cargo/rustc проверяются ещё раз | пересборка |
| 2 | Удалить `target/debug` основной копии; `target/release` с `grid-app.exe` (SHA-256 `C34FFE71…8458093`) остаётся | **16,48** | низкий: следующий `cargo test` в основной копии соберёт всё с нуля; играбельная версия не затрагивается | пересборка |
| 3 | Дедупликация `local/behavior` жёсткими ссылками (`tools/dedup_hardlinks.py --apply`); проверена на копии: 6 из 9 дампов связаны, MD5 всех 9 путей не изменился, повторный запуск ничего не находит | **68,16** | низкий: ни один путь и ни один байт не пропадает, ссылки и хеши остаются верными. Ограничение: правка такого файла «на месте» изменит все связанные пути (захваты пишутся один раз, инструменты создают новые папки) | можно скопировать обратно |
| 4 | Удалить непроцитированные прогоны той же серии (список `candidates-B-uncited-siblings-20261016.tsv`, 387 записей) | 21,19 логически; после шага 3 реально **0,97** | средний: удаление необратимо; в записях эти папки не упоминаются, а процитированный прогон той же серии остаётся | нет (только повторный прогон зонда на оригинальной игре) |
| 5 | Удалить 6 копий Ghidra-проекта | 1,40 | низкий/средний: копию можно снова сделать из `phase3`; простаивающая сессия может рассчитывать на свою копию | копирование |
| — | **Не рекомендую сейчас:** оставить в процитированных папках только `validation.json`, а сырые `.bin` удалить | до 46,75 логически | высокий: пропадает возможность перепроверить итог без нового прогона на оригинальной игре | нет |
| позже | `target/` трёх работающих сессий, когда они закончат или уйдут в архив | 26,13 | низкий | пересборка |

Итого по шагам 1–2: **50,4 ГиБ** без какого-либо риска для доказательств. С шагом 3 будет **118,6 ГиБ**, и место, занятое папкой проекта, уменьшится примерно со 171 до 52 ГиБ. Шаг 4 после шага 3 рекомендую не делать: он стоит необратимой потери, а освобождает 0,97 ГиБ.

Порядок по поручению: сначала 1 и 2 (пересобираемое), затем одобренные шаги по захватам. Никогда не трогать: установку Steam, worktree Codex, приватные файлы ярлыков, файлы, процитированные как закреплённые хеши, `target/release/grid-app.exe`, `target/` работающих сессий.

## 7. Профилактика

Одобрено владельцем и внедрено координатором 16.10 (запись F328): `build-dir`, профиль dev, правило хранения в `AGENTS.md`, очистка `target/` при архивации сессии.

1. **`build-dir` cargo вне OneDrive.** Предлагаю добавить в `~/.cargo/config.toml`:
   ```toml
   [build]
   jobs = 4
   build-dir = "C:/cargo-build/{workspace-path-hash}"
   ```
   Проверено 16.10 на cargo 1.99.0 (тестовый проект в scratch): промежуточные `deps`/`incremental`/`build` уходят в `build-dir`, а итоговый `.exe` остаётся в `target/`. Ярлыки и `tools/update_prototype.ps1` продолжают находить `target/release/grid-app.exe`. Каждый worktree получает свою подпапку (хеш пути), так что сессии не блокируют друг друга. Цена: один раз всё пересоберётся. Общий для всех `CARGO_TARGET_DIR` **не рекомендую**: параллельные сессии с разными ревизиями будут ждать блокировку сборки и пересобирать друг за другом. Когда worktree удалён, его подпапка в `C:\cargo-build` становится сиротой. Удалять её вручную на практике забывали, и к 19.10 сироты заняли 82 ГиБ. С тех пор их убирает `tools/prune_build_dirs.ps1` (раздел 9).
2. **Меньше отладочной информации.** `.pdb` занимают 9,0 из 16,5 ГиБ в `target/debug` основной копии и 10,4 из 18,2 ГиБ в `magical-cray`. Предложение для `Cargo.toml` (решает владелец: изменение общее и вызовет пересборку у всех сессий):
   ```toml
   [profile.dev]
   debug = "line-tables-only"
   [profile.dev.package."*"]
   debug = false
   ```
   На генерируемый код и детерминизм это не влияет. Ожидаемое сокращение отладочных каталогов примерно вдвое — это оценка, не замер.
3. **Жизненный цикл worktree.** Когда координатор переводит сессию в архив, удалять `target/` её worktree. Если ветка влита и изменений нет, удалять и сам worktree (`git worktree remove`). Раз в день запускать `tools/disk_report.ps1`.
4. **Правило хранения `local/` для захватов:**
   - после проверки сразу запускать `tools/dedup_hardlinks.py` на новую папку (debug/release/native и повторы ничего не стоят);
   - черновики `draft-NN`, когда записан процитированный `final`, оставлять только как `failure.md`/`validation.json`, сырые `.bin` удалять;
   - вытесненный `final-01`, если процитирован `final-02`: та же схема;
   - всё, что цитируется в записях, хранить полностью;
   - раз в неделю: `disk_report` → `classify_behavior_captures` → список кандидатов на одобрение владельцу.
5. **Зонды** могли бы сохранять сырые дампы только при расхождении, а при совпадении записывать хеш. Это изменение инструментов, отдельная задача.

## 8. Неопределённости

- Классификация «не процитировано» основана на текстовом поиске имён. Если ссылка в записях имеет форму, которую поиск не распознаёт (например, имя собрано по частям в скрипте), такая папка попадёт в кандидаты. Поэтому шаг 4 идёт отдельным одобрением и после шага 3.
- Статус «работает»/«простаивает» снят около 06:00 16.10 и перед удалением проверяется снова.
- Нагрузка от `OneDrive.Sync.Service` — наблюдение без установленной причины.

## 9. Сиротские папки сборки (19.10.2026)

Владелец заметил, что на C: снова мало места. Замер сделал координатор 19.10 около 02:20. Свободно было **56,5 ГиБ** из 931.

| Что | Логически, ГиБ | Чьё | Решение |
|---|---:|---|---|
| `C:\cargo-build` всего | 141,4 | наше | |
| — папки 14 живых копий: основная, 10 worktree сессий, `local/lemans/base-src`, 2 worktree Codex | 56,6 | наше | оставить |
| — **сироты: 22 папки, которые не использует ни одна живая копия** | **81,9** | наше | 20 удалены (74,0); 2 моложе 6 ч оставлены |
| — `seed`, `perf-android` | ≈2,9 | наше | оставить |
| `local/`: из них `behavior` 78,5 логически, после дедупликации 16.10 реально ≈15 | 92,8 | наше | без изменений |
| `.claude/worktrees/*`: исходники и `target/` с итоговыми exe | 8,9 | наше | без изменений |
| `%TEMP%\claude`: папки сессий, работавших до переезда из OneDrive | ≈7,4 | наше | сначала классификатор разрешений не дал удалить общие scratch-папки других сессий. После одобрения владельца удалены 20 папок, освобождено 6,81 ГиБ, свободно стало 131,7 ГиБ |
| `%LOCALAPPDATA%\NVIDIA\DXCache` | 64,3 | кэш шейдеров драйвера; растёт с апреля от игр владельца | не трогал |
| `%LOCALAPPDATA%\Google\Play Games\…\userdata.img` | 512 логически | разрежённый файл, на диске 0,66 ГиБ | не проблема |
| `~/.codex/worktrees` | 18,0 | Codex | не трогал |

В папках `%TEMP%\claude` лежат логи фоновых задач на 1,6 и 0,75 ГиБ, копии Ghidra-проекта и `vd-target`. Самые свежие файлы там от 16.10.

**Причина.** Каждая копия собирает в свою папку `C:\cargo-build\{хеш пути}` (F328). При архивации сессии координатор удалял `target/` и сам worktree. Но после F328 в `target/` остаются только итоговые exe. Промежуточная сборка, от 2 до 11 ГиБ на копию, лежит в `C:\cargo-build`, и `git worktree remove` её не удаляет. Так же остаются папки сборки временных worktree, которые сессии создают для проверок. Правило «удалять вручную» из раздела 7.1 не выполнялось.

**Как сопоставлено.** Для каждой копии из `git worktree list` команда `cargo metadata --format-version 1 --no-deps --offline` сообщает её `build_directory`. Остальные папки вида `XX\<14 hex>` считаются сиротами. По содержимому папки владельца не определить: пути к исходникам в dep-info относительные.

**Сделано.** Написан `tools/prune_build_dirs.ps1`. По умолчанию это пробный прогон, `-Apply` удаляет.
- Живые папки скрипт берёт из `git worktree list` и `cargo metadata`.
- Сирота с файлом моложе `-MinIdleHours` (по умолчанию 6 ч) остаётся: в неё может собирать scratch-проект, который не является worktree.
- `seed` и другие именованные папки скрипт не трогает.
- `-ForWorktree <путь> -Apply` удаляет папку сборки одной копии. Запускать **до** `git worktree remove`.

Пробный прогон дал тот же список, что ручное сопоставление. Прогон с `-Apply` удалил 20 папок на 73,97 ГиБ: `01, 2b, 48, 4b, 6c, 77, 80, 81, 9c, a0, a7, aa, be, e0, ea, f9`, обе папки в `fe`. Последние изменения в них были с 16.10 15:00 по 18.10 15:22. Удалены и 7 пустых родительских папок. По правилу 6 ч оставлены две папки, их уберёт следующий прогон:
- `21\038a71657892fc`: 3,80 ГиБ, изменена 18.10 в 22:18;
- `7d\2d85bebf568e06`: 4,11 ГиБ, изменена 18.10 в 23:07.

Свободно на C: стало **125,3 ГиБ**. Во время удаления в живых worktree шли три тестовые сборки; их папки не тронуты.

**Профилактика.**
- При архивации сессии: `prune_build_dirs.ps1 -ForWorktree <worktree> -Apply` перед `git worktree remove`.
- При периодической проверке лимитов координатор запускает `prune_build_dirs.ps1 -Apply`.
- Правило записано в `AGENTS.md`.


### Size cap: `tools/cap_build_dirs.ps1` (owner, 7 December 2026)

`prune_build_dirs.ps1` removes only orphans. Build dirs of checkouts that still exist are live
to it, so they were never removed. On 7 December `C:\cargo-build` held 230 GB:
- 57 build dirs of Codex staging checkouts (`~/.codex/worktrees/grid-graphics-delivery/Reassembly/local/source-staging/*`), 149 GB, about 3.2 GB each;
- four Claude worktrees, 10 to 22 GB each;
- Codex's main checkout, about 12 GB.

The owner set a cap of 150 GB for all agents. The cap is 150 GiB (1024³ bytes).

**Rules.**
- `cap_build_dirs.ps1` measures every folder under the root. It uses compiled enumeration, not du over C:.
- At or under `-LimitGB` (150) it stops.
- Over the limit, it evicts until the total is at or under 80 % of the limit (`-TargetRatio`, hysteresis), in this order. Each step takes the least recently used first, by the newest file:
  1. orphans;
  2. `debug` and `{triple}\debug` profile dirs inside live build dirs (we build release only);
  3. whole live build dirs.
- It never touches:
  - `seed`, `cap-build-dirs`, the lock folders or any other folder not named `{2 hex}\{14 hex}`;
  - a dir with a file changed in the last 2 h (`-MinIdleHours`);
  - the build dir of a live holder or queue waiter of the build, gpu or push lock;
  - a build dir from which a process is running;
  - any tree that contains a junction or other reparse point (`refuse`, as in L10).
- Sources and worktrees are never touched, only build dirs.
- After an eviction, the checkout's next cargo command rebuilds. On an empty build dir, `tools\seed_build_dir.ps1` restores the dependencies in seconds.
- The delete checks live in `tools/build_dir_lib.ps1`, which `prune_build_dirs.ps1` now shares.
- Dry run by default; `-Apply` deletes. One run at a time (`run.lock`).
- Each run writes its output to `C:\cargo-build\cap-build-dirs\last-run.txt` and one verdict line to `cap.log` there.
- `-SelfTest` builds a synthetic root in %TEMP%. It checks the order, the hysteresis, the recent, holder, named and junction cases, and that a run under the limit evicts nothing.

**Triggers.**
- `tools/build_lock.ps1` starts `-Apply -Quiet` detached on a lock acquisition when the stamp is older than 30 min. The build is not delayed (docs/TOOLCHAIN.md, "Build lock").
- The Windows scheduled task **"DRIG cap build dirs"** runs `C:\Dev\Reassembly\tools\cap_build_dirs.ps1 -Apply -Quiet` hourly. It runs under the current user with no admin, through `conhost --headless`, so no window opens. Register it again with `cap_build_dirs.ps1 -RegisterTask` from any checkout; the task always points at the main checkout's copy, so that checkout must have the script.

The first numbers are in [F1148](../log/F1148.md).

## 10. Graphics session retention (owner instruction, 25 October 2026)

At the end of every graphics work session, inspect its own worktree and record
free space before/after plus an exact deletion manifest. Search log/, docs/ and
local/handoff/ for each capture folder before deleting evidence. Keep cited
captures in full and retain cited PNGs. For superseded uncited runs, keep logs,
validation/summary/failure notes and representative PNGs; retire raw rgba16f,
intermediate binary dumps and copied build artifacts. Archive builds with source
revision and SHA-256 rather than retaining an executable in each capture folder.
Current playable launcher targets/dependencies and SDK sources remain working;
they are runtime inputs, not disposable archived builds. Never remove the private
original-game executable as though it were a rebuildable Rust artifact.

Run tools/dedup_hardlinks.py --apply on retained immutable capture folders.
Identical logical bytes linked together are not extra physical savings; report
actual disk free-space change separately, since other sessions can affect it.
Keep a manifest of retired artifact paths, sizes and SHA-256 before removal.
Do not edit hardlinked captures in place. Do not touch C:/Dev/Reassembly/local,
Steam, or build directories of other checkouts. Existing prune-before-worktree-
removal rules continue to apply; routine capture cleanup does not remove a live
worktree or its build directory. G278 records the first graphics sweep.


### Windows junction safety (G278 incident)

`os.walk(..., followlinks=False)` alone traverses Windows directory junctions.
The cleanup tool now prunes directory symlinks/junctions explicitly and refuses a
linked root. The isolated NTFS control verifies both refusal and actual ordinary
hardlinking while external fixture inode/content remain unchanged. Inventory and
cleanup must use the same no-junction boundary, including nested asset overlays.

The first graphics per-folder sweep exposed this defect in the existing tool:
527 aliases were introduced through the clear-sky asset overlay into the original
Steam installation. Exact byte contents are preserved, but link topology changed.
The prepared byte-preserving undo is blocked by automatic approval review under
the owner's original-installation no-touch rule; explicit owner approval remains
required. Do not treat cleanup as fully resolved until that correction is handled.
All targets, SHA and actual reports remain in the private G278 cleanup evidence.

## 11. Idle worktrees and real sizes (3 November 2026)

Explorer and `tools/disk_report.ps1` count every NTFS hard link in full, so `local/` looked like 80 GB while it held 29.7 GB on disk (`local/behavior`: 68.7 GB logical, 15.0 GB physical after the hard-link dedup). Reports give the physical size as well, counting each file id once.

Finished sessions' worktrees are retired, not kept: once a session has had no activity for 7 days, has no tracked changes and no commits outside origin/main, the weekly report lists it, and after the owner's OK the coordinator zips its `local/` into `local/worktree-evidence/<name>/local.zip` (files up to 50 MB, no exe/pdb/so/apk/dll/spool, with a `NOT-COPIED.tsv` manifest and `local/handoff/` unzipped), prunes its build dir, removes the worktree and archives the session. The first run retired ten worktrees and freed 31 GB (F-entry "Ten idle worktrees retired").

## 12. Who fills the disk: `tools/disk_audit.py` (26 November 2026)

The owner often asks whether Claude or Codex filled the disk. `py -I tools/disk_audit.py` answers it in about 20 s, read-only.
- It measures every checkout. The owner comes from the path: `.claude/worktrees` is Claude, `~/.codex/worktrees` is Codex, the main checkout is shared.
- It maps each checkout to its build dir under `C:/cargo-build` with `cargo metadata`. A build dir that no live checkout uses is listed as `orphan` and can be removed with `prune_build_dirs.ps1`.
- It also measures `local/*`, `E:/DRIG-local`, the Claude data folders (`~/.claude`, Temp/claude, the desktop app data), the Codex data folders (`~/.codex/sessions` and the rest), the toolchains and Temp.
- Hard-linked files under `local/` and `target/` count once.
- Each run saves a snapshot in the main checkout's `local/disk-audit/` and prints the growth per entry since the previous run, plus the bytes written in the last `--recent` hours (default 24). This shows the source of a sudden fill even on a first run.
- The last line is the verdict: free space on C:, the bytes written per owner, and the top writer.

First run, 26 November 2026, with C: at 24.9 GB free of 931 GB:

| Owner | Size, GB | Written in 24 h, GB |
|---|---:|---:|
| Claude | 117.1 | 42.8 |
| Codex | 106.7 | 26.0 |
| Shared (main checkout, seed, E:) | 68.4 | 1.1 |

- Each active worktree's build dir is 4–23 GB. Release builds and the Android targets go there, so the APK series wrote 13–14 GB each night in the GPU and phone-executor build dirs.
- The largest single entries:
  - the Codex worktree `grid-graphics-delivery`: 55.9 GB, with its staging checkouts under `local/source-staging`;
  - `~/.codex/sessions`: 16.9 GB of rollout logs;
  - the build dir of the idle `mac-perf` session: 23.0 GB.

### 12.1 All repositories and agent projects (26 November 2026, later the same day)

The owner asked to cover Codex's other projects, their repositories and sessions, and every repository on the PC. The script now does this, in about 30–55 s:
- It finds repositories in two ways:
  - a shallow scan for `.git`: C:/ and E:/ two levels deep, the home folder, Documents, OneDrive, `~/source/repos`;
  - every folder the agents list as a project: `[projects.'…']` in `~/.codex/config.toml`, the `projects` keys of `~/.claude.json`, and the working folder (`cwd`) in the first record of every Codex session.
- Repositories are grouped by their git common dir, and `git worktree list` gives each one's checkouts. Folders under `<repo>/.claude/worktrees` and `~/.codex/worktrees` that git no longer lists are shown as `(unregistered)`.
- Another repository's main checkout belongs to the agent that works there, if only one agent does.
- Each checkout's build dir is mapped with `cargo metadata`, so build dirs of other Rust repositories are no longer orphans.
- Agent project folders outside every repository are measured as `<agent> folder: <path>`.
- The session logs are split by project:
  - Codex sessions by the `cwd` of their first record. Codex stores older sessions as `.jsonl.zst`; their first line is decompressed with Python 3.14's `compression.zstd`.
  - Claude transcripts by matching the `~/.claude/projects` folder name against each known path, with every character other than A–Z, a–z and 0–9 replaced by `-`.
- A new "By project" table sums every entry by repository or agent folder. The snapshot also lists the repositories found.

Run of 26 November 2026, 16:15, after the `mac-perf` build dir was deleted (C: 44 GB free):

| Project | Size, GB | Written in 24 h, GB |
|---|---:|---:|
| Reassembly (this project, all checkouts, build dirs, `local/`, E:, sessions) | 250.6 | 62.9 |
| `C:/Dev/Decomps/toca-race-driver-3` (Codex) | 126.8 | 12.0 |
| `C:/Dev/Rehancer` (Codex) | 23.4 | 0.0 |
| `~/OneDrive/Документы/Reassembly` (the old project folder, not a repository; Codex sessions) | 11.6 | 4.4 |
| `~/Documents/Codex` (Codex scratch folders and their sessions) | 2.1 | 0.0 |

By owner: Codex 257 GB (38 GB written in 24 h), Claude 94 GB (41 GB), shared 68 GB (1 GB).
- Codex's other projects are its largest share. The single largest checkout on the PC is Codex's `toca-race-driver-3`: 127 GB, 12 GB written in 24 h.
- 11.4 GB of Codex session logs are still filed under the old OneDrive project path.

## 13. Debug build dirs and the low-disk threshold (2 December 2026, L05 and L06)

Items L05 and L06 of docs/LEFTOVER_AUDIT_2026-12-02.md (F1118).

**L06: why build dirs hold `debug/`.** The seed (`C:\cargo-build\seed`) holds only release artifacts. A measurement on 2 December with WizTree and `local/bundle-t/debug_audit.py`: the `debug/` subfolders of all build dirs held 27.9 GiB; `release/` held 81.6 GiB. Three build dirs held all of it:
- 13.09 GiB: the `mac-perf` worktree;
- 9.60 GiB and 5.24 GiB: two Codex `grid-graphics-delivery` checkouts.

Their test executables are the grid-app integration tests (`atmosphere_ssao_bind_groups` and others), `grid_android` and `grid_app`. That is the target set of `cargo td -p grid-app`. Until L06 the `td` alias was `test --tests` in the dev profile, and AGENTS.md recommended it "while working". Every worktree that used it compiled all of Bevy again in debug: 5 to 13 GiB per build dir, plus the compile time. Plain `cargo test`, `check` or `clippy` without `--release` do the same.

Fix: `td` is now `test --release --tests` (.cargo/config.toml), so it reuses the seed. AGENTS.md and docs/TOOLCHAIN.md say to use the release profile for every cargo run. The existing `debug/` folders belong to live worktrees; the daily cleanup does not delete them, because the owner authorized only orphans and stale temp folders. They go when their worktree is archived (`prune_build_dirs.ps1 -ForWorktree`).

**L05: the daily cleanup had no free-space threshold.** On 30 November C: had 6.7 GiB free, and the daily task (`reassembly-daily-disk-cleanup`) deleted nothing: there were no orphans, and the consumers were live worktrees. It also skipped the run entirely on a day without commits or builds. The new rule:
- below 20 GiB free on C:, the run counts as a low-disk run, even on a day without activity;
- a low-disk run deletes orphans idle for more than 1 h (`-MinIdleHours 1`) instead of 6 h, and nothing else;
- it measures the five largest build dirs (with their `debug/` and `release/` split and owning worktree) and the five largest `local/` folders with WizTree;
- its record and its answer start with `МАЛО МЕСТА: C: <N> GiB свободно`, followed by the three largest consumers, so the coordinator and the owner see it.

The task prompt lives outside the repository (`~/.claude/scheduled-tasks/reassembly-daily-disk-cleanup/SKILL.md`), and only the coordinator or the owner can change it. The drafted prompt for this rule is in `local/bundle-t/cleanup_prompt.md` in the bundle T worktree.

**L10: junction safety.** Since 2 December, `prune_build_dirs.ps1` refuses to walk or delete any build dir that is a reparse point or contains one. It also deletes only `C:\cargo-build\<2 hex>\<14 hex>` folders whose parent is the build root, and prints `refuse <dir> <reason>` for anything else. The check was ported from Codex's commit 4621f80b (the G278 junction incident, section 10).

## 14. Cold evidence in the HSE cloud archive (7 December 2026)

**`local/behavior` is no longer on this PC.** `E:\DRIG-local` (about 57 GiB logical, all of it cited `local/behavior` evidence, section 4) no longer exists. It was packed on 5 and 6 December into 17 ZIPs, 23,356,562,436 bytes in all, one per folder `R:\HSE\Projects\drig\archives\2026\e-drig-import-<12 hex>\e-drig-import-<12 hex>.zip`. The `local/behavior` junction in the main checkout and the junctions `clever-shaw-adfaed`, `phone-proxy-9a74e5` and `strange-chatelet-50e865` in `local/worktree-evidence` still point there and now dangle. Do not delete through them or recurse into them; a tool that walks `local/` must skip reparse points.

Member names start at `behavior/...`, which is `local/behavior/...` without the `local/` prefix. Each ZIP embeds `__hse_e_import_manifest.jsonl` with one JSON line per member: `Relative`, `Bytes`, `Ticks` (the original modification time) and `Sha256`. Checked on `e-drig-import-623392f59e2b`: 3,279 `behavior/` members, 3,879,930,419 logical bytes in a 352,640,200-byte ZIP.

To restore one cited run:
1. Find the ZIP. Read the member list or the manifest of each ZIP (Python `zipfile.ZipFile(path).namelist()` reads only the central directory) and look for `behavior/<run>/`.
2. Extract only those members to a new folder outside the junction, for example `local/behavior-restore/<run>/`.
3. Check each file's SHA-256 against its manifest line before you use it.

Never recreate `E:\DRIG-local` or the junction targets by hand.

Claude's October evidence in `local/`, two cold folders of the `mac-perf` worktree and most of `local/worktree-evidence` followed on 7 December into `R:\HSE\Projects\grid\evidence\2026\2026-12-07-*`. The log entry "Archive cold Claude local evidence to HSE" lists the batches and what stayed local. Those ZIPs use `local/...` member names and embed `_archive_inventory.json` (path, bytes, SHA-256); restore works the same way.
`tools/restore_archive_zip.py` restores these ZIPs: it extracts members under `--dest` at their member path, checks each file's SHA-256 against `_archive_inventory.json`, never overwrites a different file and takes `--only <prefix>` for part of a ZIP. For example, `py -I tools/restore_archive_zip.py --dest . --only local/driving/ R:/HSE/Projects/grid/evidence/2026/2026-12-07-main-local-october/driving.zip` run in the main checkout puts `local/driving/` back. A second copy of the same ZIPs is in `D:\backup\Grid-claude-cold\2026-12-07-<batch>`.

**The research copy of the game, `C:\Users\debros\Tools\grid-research\grid-compat`, is archived too (owner approval, 7 December 2026).** Many docs and tools launch or read `grid-compat\grid.exe` there (docs/OWNER_ASSISTED_TESTING.md, docs/COMPATIBILITY_MEMORY_PATCHES.md, docs/REFERENCE_DRIVING_INPUT.md, docs/GAMEPLAY_RECORDING_GUIDE.md, the `tools/capture_grid_*` and `tools/read_grid_*` scripts). Restore it before any of them, to the same non-Cyrillic path:

    py -I tools/restore_archive_zip.py --dest C:/Users/debros/Tools R:/HSE/Projects/grid/evidence/2026/2026-12-07-grid-compat

Members are named `grid-research/grid-compat/...`; one ZIP per top folder (`grid-compat--cars.zip`, `grid-compat--audio.zip`, ...) plus `grid-compat--_files.zip` for the files at the top, including `grid.exe` and its two variants. After the restore, `grid.exe` must hash to `B1DA1B2D9469FB0C973DBAAAD29B230C1567F212C54DE849326F80B4AECE34A6`. The D: copy of the ZIPs is under `D:\backup\Grid-claude-cold\2026-12-07-grid-compat\<part>` (pass all three part folders). The original Steam installation is untouched.
