# Validación de solicitudes y Problem Details

El starter `linda-starter-validation` ofrece validación declarativa de structs, un extractor JSON que bloquea entradas inválidas antes del controller y respuestas de error `application/problem+json`. La feature de la fachada es `validation`; habilita también `web` porque `ValidatedJson` es un extractor Axum.

## Derive `Validate`

Importa el derive desde la fachada y aplica las reglas a los campos. La app debe declarar `serde` como dependencia directa con la feature `derive` para poder deserializar sus DTOs:

```toml
serde = { version = "1", features = ["derive"] }
```

```rust
use serde::Deserialize;

#[derive(Deserialize, linda::Validate)]
struct NewAccount {
    #[validate(required, length(min = 3, max = 40))]
    username: String,
    #[validate(required, email)]
    email: String,
    #[validate(range(min = 18, max = 120))]
    age: u8,
    #[validate(length(max = 80))]
    display_name: Option<String>,
}
```

`Validate::validate()` recopila todas las violaciones en el orden de los campos y reglas; no se detiene en la primera. `Validate::is_valid()` devuelve un booleano cuando solo se necesita esa consulta.

| Regla | Tipos admitidos y comportamiento |
| --- | --- |
| `required` | `String`/`str`: no vacío tras `trim`; `Option<T>`: `Some`; `Vec<T>`: no vacía. En una opción, combina con `length(min = 1)` si una cadena vacía también debe rechazarse. |
| `length(min = N, max = N)` | `String`/`str`: cuenta puntos de código Unicode, no bytes UTF-8; `Vec<T>`: cuenta elementos. En `Option<T>` omite `None`. Al menos un límite y enteros no negativos; `min` no puede superar `max`. |
| `range(min = N, max = N)` | Comparación inclusiva mediante `<` y `>`; está pensada para tipos numéricos que implementen `PartialOrd` y `Display`. Para `Option<T>` omite `None`. Al menos un límite literal numérico. |
| `email` | Comprobación estructural básica de una dirección. En `Option<T>` omite `None`. No es validación RFC completa, comprobación de dominio ni verificación de entrega. |
| `uuid` | Comprobación de formato UUID canónico RFC 9562 (`8-4-4-4-12` dígitos hexadecimales). En `Option<T>` omite `None`. |
| `url` | Comprobación de URL `http://` o `https://` con host no vacío y sin espacios ni caracteres de control. En `Option<T>` omite `None`. |
| `slug` | Identificador ASCII amigable para rutas (`^[a-z0-9]+(-[a-z0-9]+)*$`). En `Option<T>` omite `None`. |

El derive admite structs con campos nombrados. Actualmente no valida structs tuple/unit, enums, reglas entre varios campos, validación anidada ni alias `serde(rename)`; el `field` del error es el nombre Rust. Los tipos de campo que no implementan la regla requerida producen un error de compilación en la expansión/chequeo de tipos.

## `ValidatedJson<T>` en Axum

El extractor deserializa el body como JSON, ejecuta `Validate` y solo entrega el valor al handler si no hay errores:

```rust
use axum::Json;
use linda::validation::ValidatedJson;

async fn create_account(
    ValidatedJson(input): ValidatedJson<NewAccount>,
) -> Json<Account> {
    // Solo se ejecuta si JSON se deserializó y las reglas pasaron.
    Json(Account::from(input))
}
```

Para rutas creadas con `#[rest_controller]`, `ValidatedJson<T>` funciona como extractor tipado estándar de Axum:

```rust
#[post]
async fn create(&self, ValidatedJson(input): ValidatedJson<NewAccount>) -> Json<Account> {
    Json(self.service.create(input).await)
}
```

Errores de constraints responden **422 Unprocessable Content** y un `ProblemDetails` con:

```json
{
  "type": "about:blank",
  "title": "Unprocessable Content",
  "status": 422,
  "detail": "La solicitud contiene errores de validación",
  "instance": "/api/accounts",
  "errors": [
    { "field": "username", "code": "min_length", "message": "debe tener al menos 3 caracteres o elementos" }
  ]
}
```

JSON malformado o `Content-Type` incorrecto conserva el status HTTP que habría producido el extractor JSON de Axum, pero se normaliza el cuerpo a Problem Details genérico; no se devuelve el detalle interno del parser. El `instance` identifica la ruta solicitada.

`ValidationErrors` implementa `IntoResponse`, de modo que también se puede validar de forma manual y propagar errores desde servicios/controllers. `ProblemDetails` es un builder reutilizable para producir respuestas RFC 9457 con status, title, `type`, detail e instance propios.

## Seguridad y límites

- Las violaciones incluyen nombre de campo, código estable y mensaje; no conservan ni serializan el valor rechazado.
- No hay validación de reglas de negocio entre campos, sanitización, autorización ni límite de tamaño del body. Define límites de entrada y checks de negocio por separado.
- Las reglas `email` y `range` tienen alcance deliberadamente acotado; no reemplazan una librería especializada cuando el dominio requiere reglas completas.
- La feature no infiere JSON Schema ni actualiza automáticamente `/openapi.json`; documenta manualmente los status/responses de validación con `OpenApiOperation`.
- La aplicación debe decidir cómo traducir mensajes de usuario y qué status utilizar para otras familias de error.

## Pruebas

Prueba `Validate::validate()` como unidad y `ValidatedJson` a través de `TestClient` en proceso. Comprueba status, `Content-Type`, campos/códigos de `errors`, que una petición inválida no cambie el repositorio y que los valores rechazados no aparezcan en la respuesta.
