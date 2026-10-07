"""Document /actuator/conditions across the docs."""

from pathlib import Path

# --- indice -----------------------------------------------------------------
path = Path('docs/indice.md')
text = path.read_text()
old = '- [Logging y niveles en runtime](logging.md)'
new = '- [Logging y niveles en runtime](logging.md)\n- [Autoconfiguración y condiciones](autoconfiguracion.md)'
assert old in text, 'indice'
path.write_text(text.replace(old, new, 1))

# --- configuracion: point to the new page --------------------------------
path = Path('docs/configuracion.md')
text = path.read_text()
old = 'Para un nombre punteado, la macro también busca la forma normalizada'
new = ('Cada evaluación de `configure_if` (y de `configure_if_named` / `apply`) queda registrada en el contexto, '
       'así que `/actuator/conditions` explica qué se aplicó y qué se omitió. Ver [Autoconfiguración y condiciones](autoconfiguracion.md).\n\n'
       'Para un nombre punteado, la macro también busca la forma normalizada')
assert old in text, 'configuracion'
path.write_text(text.replace(old, new, 1))

# --- operacion --------------------------------------------------------------
path = Path('docs/operacion.md')
text = path.read_text()
old = '| `/actuator/beans` |'
assert old in text, 'operacion table'
row = ('| `/actuator/conditions` | `{"contexts":{"application":{"positiveMatches":{...},"negativeMatches":{...},'
       '"unconditionalClasses":[]}}}` con el informe de condiciones evaluadas; extensión de Linda basada en la forma de Spring Boot. |\n')
# Insert right after the beans row.
beans_row_end = text.index('\n', text.index(old)) + 1
text = text[:beans_row_end] + row + text[beans_row_end:]

old = '`/actuator/loggers` expone el `LogRegistry`'
new = ('`/actuator/conditions` publica el `ConditionsReport` del contexto agrupado por nombre: cada evaluación aparece en '
       '`positiveMatches` o `negativeMatches` con su requisito (`condition`) y el estado observado (`message`). '
       '`unconditionalClasses` queda vacío porque en Linda toda evaluación pasó por una condición. Sin contexto adjunto responde vacío. '
       'Detalles en [Autoconfiguración y condiciones](autoconfiguracion.md).\n\n'
       '`/actuator/loggers` expone el `LogRegistry`')
assert old in text, 'operacion prose'
path.write_text(text.replace(old, new, 1))

# --- funcionalidades --------------------------------------------------------
path = Path('docs/funcionalidades.md')
text = path.read_text()
old = '- Beans condicionales por perfil con `#[profile]` y `register_*_if_profile`, además de condiciones de propiedad y de componente en `linda-autoconfigure`.'
new = ('- Beans condicionales por perfil con `#[profile]` y `register_*_if_profile`, además de condiciones de propiedad y de componente en `linda-autoconfigure`.\n'
       '- Autoconfiguraciones con `AutoConfiguration` + `apply` y un informe de condiciones (`/actuator/conditions`) que explica cada decisión.')
assert old in text, 'funcionalidades'
path.write_text(text.replace(old, new, 1))

# --- arquitectura -----------------------------------------------------------
path = Path('docs/arquitectura.md')
text = path.read_text()
old = '## Logging'
new = ('## Condiciones y autoconfiguración\n\n'
       '`configure_if` evalúa una condición contra el entorno y los beans registrados, y antes de ejecutar el closure anota el '
       'resultado en el `ConditionsReport` del contexto. `AutoConfiguration` + `apply` agrupan nombre, lista de condiciones '
       '(`Box<dyn DescribedCondition>`, la vista object-safe de `Condition`) y registro; basta con que falle una condición para '
       'omitir la configuración, y cada evaluación queda registrada por separado para que `/actuator/conditions` muestre el motivo '
       'exacto. El informe es un `RwLock<Vec<ConditionEntry>>` compartido por los clones del contexto, con entradas en el orden en '
       'que se aplicaron las configuraciones. Detalles en [Autoconfiguración y condiciones](autoconfiguracion.md).\n\n'
       '## Logging')
assert old in text, 'arquitectura'
path.write_text(text.replace(old, new, 1))

# --- testing ----------------------------------------------------------------
path = Path('docs/testing-y-desarrollo.md')
text = path.read_text()
old = '- El planificador se cubre en `linda-core`'
new = ('- Las condiciones se cubren en `linda-autoconfigure`: cada condición describe su requisito y su observación (perfiles activos, '
       'valor o ausencia de la propiedad, componente registrado o no), `configure_if` anota positivo y negativo en el contexto, '
       '`configure_if_named` etiqueta la entrada y también registra la evaluación cuando el closure falla, y `apply` exige que todas '
       'las condiciones coincidan (una sola que falle omite la configuración y deja la traza). El endpoint de actuator fija el JSON '
       'agrupado, el caso sin contexto y el orden del mapa, y Petclinic comprueba la auto-configuración real (`petclinic.audit-trail`) '
       'en `dev` y en `prod`, incluido el contador de eventos del bean.\n'
       '- El planificador se cubre en `linda-core`')
assert old in text, 'testing'
path.write_text(text.replace(old, new, 1))

# --- README: auto-configuration section ------------------------------------
path = Path('README.md')
text = path.read_text()
old = '''### Auto-configuration

Runtime conditions are deterministic and work with `Environment` and `ApplicationContext`:

```rust
use linda::autoconfigure::{Condition, PropertyCondition};
let condition = PropertyCondition::equals("feature.cache", "true");
assert!(condition.matches(&context));
```
'''
new = '''### Auto-configuration

Runtime conditions are deterministic and work with `Environment` and `ApplicationContext`: `PropertyCondition` (`equals`, `present`, `match_if_missing`), `ProfileCondition` (`any`, `all`, `not`), and `MissingComponentCondition<T>`. Each one reports its requirement (`description`) and the observed state (`observation`), which is what feeds the condition report.

```rust
use linda::autoconfigure::{apply, AutoConfiguration, DescribedCondition, PropertyCondition};

struct Cache;

impl AutoConfiguration for Cache {
    fn name(&self) -> &'static str {
        "linda.cache"
    }

    fn conditions(&self) -> Vec<Box<dyn DescribedCondition>> {
        vec![Box::new(PropertyCondition::equals("cache.enabled", "true"))]
    }

    fn configure(&self, context: &linda::core::ApplicationContext) -> Result<(), linda::core::ContextError> {
        context.register(String::from("cache"))?;
        Ok(())
    }
}

let applied = apply(&Cache, &context)?; // every condition must hold
```

`configure_if` / `configure_if_named` evaluate a single condition and record it, and `apply` runs an `AutoConfiguration` whose conditions all matched. Every evaluation lands on `ApplicationContext::conditions()` as a `ConditionEntry { name, condition, matched, message }`, and `/actuator/conditions` exposes them grouped as `positiveMatches` / `negativeMatches` in Spring Boot's shape. See [Auto-configuration](docs/autoconfiguracion.md).
'''
assert old in text, 'readme'
path.write_text(text.replace(old, new, 1))

# --- angular docs -----------------------------------------------------------
path = Path('examples/petclinic-angular/README.md')
text = path.read_text()
old = 'y el nivel del logger `ROOT` de `/actuator/loggers` (`log INFO`).'
new = 'el nivel del logger `ROOT` de `/actuator/loggers` (`log INFO`) y el ratio de condiciones evaluadas de `/actuator/conditions` (`2/3 reglas`).'
assert old in text, 'angular readme'
path.write_text(text.replace(old, new, 1))

path = Path('docs/angular-integration.md')
text = path.read_text()
old = 'el nivel del logger `ROOT` de `/actuator/loggers`'
new = 'el nivel del logger `ROOT` de `/actuator/loggers`, el ratio de condiciones evaluadas de `/actuator/conditions`'
assert old in text, 'angular docs'
path.write_text(text.replace(old, new, 1))
print('docs updated')
