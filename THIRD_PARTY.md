# Заимствования из чужого кода

Здесь записано всё, что взято из чужих проектов (код целиком, куски кода или устройство, повторённое почти построчно).
Код под MPL (Nova) не копируем. Если пишем «по мотивам», значит, порядок шагов и названия сверены с источником, а текст набран заново.

| Что | Откуда | Лицензия | Где у нас |
|---|---|---|---|
| Порядок разрешения экспортов (ResolveExport с множеством посещённых пар, признак «неоднозначно» при export *), список имён экспорта (GetExportedNames) | Boa, `core/engine/src/module/source.rs` и `module/mod.rs`, https://github.com/boa-dev/boa | Unlicense OR MIT | `jspack/src/jsvm/modules.rs` (`mod_resolve_export`, `mod_exported`) |
| Порядок связывания (Link: откат состояния модулей при ошибке) и выполнения (InnerModuleEvaluation: индекс обхода, наименьший достижимый предок, стек, общий статус «ошибка» для всего стека) | Boa, `core/engine/src/module/source.rs`; ECMA-262 §16.2.1.5.3–16.2.1.5.4 | Unlicense OR MIT | `jspack/src/jsvm/modules.rs` (`mod_link`, `mod_eval_inner`, `mod_evaluate`) |
| Состав записи о модуле (запросы, косвенные экспорты, локальные экспорты, star-экспорты) | Boa, `core/engine/src/module/source.rs` (поля ModuleInfo / LoadedModule) | Unlicense OR MIT | `jspack/src/jsvm/modules.rs` (`ModRec`, `ModInfo`) |

Не перенесено намеренно: дефект Boa в `async_module_execution_fulfilled` (отказ вызывается с исходным модулем вместо текущего).
