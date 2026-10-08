# Windows: toolchain MSVC y errores de enlazado

Linda es un workspace de Rust normal: en Windows los targets `*-pc-windows-msvc`
enlazan con `link.exe`, y `link.exe` busca cada biblioteca que necesita en las
carpetas de la variable `LIB`. Cuando falta un componente de Visual Studio —o se
desinstaló un toolset o un Windows SDK y sus rutas se quedaron en el entorno— el
enlazado falla al compilar el *build script* de alguna crate y `cargo build`
nombra una biblioteca que no tiene nada que ver con el código que estabas
compilando:

```text
LINK : fatal error LNK1104: no se puede abrir el archivo 'msvcrt.lib'
error: could not compile `serde_core` (build script) due to 1 previous error
error: could not compile `serde` (build script) due to 1 previous error
```

Suele salir en racimo: los *build scripts* de `proc-macro2`, `quote`, `serde` y
`serde_core` se compilan a la vez, así que el mismo error aparece varias veces
con `error: build failed, waiting for other jobs to finish...`.

Esta guía explica qué necesita el toolchain, cómo diagnosticarlo en un minuto y
qué se hace en cada caso.

## Qué necesita Linda

- Rust estable 1.88 o posterior (`rustup` con el target por defecto
  `x86_64-pc-windows-msvc`). Consulta `rustc -vV`: la línea `host:` dice qué
  target usa por defecto.
- Una instalación de Visual Studio (o *Build Tools*) con **Desktop development
  with C++**, el toolset MSVC (v143 en VS 2022, v145 en VS 2026, o el *Preview*)
  y un **Windows SDK** (10 u 11). El `link.exe`, el `cl.exe` y las bibliotecas
  del CRT salen de ahí.
- Para el adaptador SQLite opcional, `cl.exe` en el `PATH` (es el compilador C
  que necesita `libsqlite3-sys`). Los pools PostgreSQL y MySQL no lo requieren.

El instalador `install.ps1` comprueba esto antes de empezar y `tools/check-windows-toolchain.ps1`
lo detalla cuando algo falla. La comprobación del instalador se puede saltar
(`.\install.ps1 -SkipToolchainCheck`, o `LINDA_SKIP_TOOLCHAIN_CHECK=1`) cuando
se sabe que el enlazado se resuelve de otra forma —los smoke tests lo hacen,
porque simulan el compilador y no enlazan nada—.

## De dónde sale cada biblioteca

`rustc` no pasa rutas de bibliotecas: pasa nombres, y el enlazador los busca en
`LIB`. Estas son las que pide al enlazar un binario con `std`:

| Biblioteca | La aporta | Carpeta habitual |
| --- | --- | --- |
| `msvcrt.lib`, `vcruntime.lib`, `oldnames.lib` | Toolset MSVC | `…\VC\Tools\MSVC\<versión>\lib\<arch>` |
| `libucrt.lib` (o `ucrt.lib`) | Windows SDK, UCRT | `…\Windows Kits\10\Lib\<versión>\ucrt\<arch>` |
| `kernel32.lib`, `userenv.lib`, `ws2_32.lib`, `ntdll.lib`, `dbghelp.lib` | Windows SDK, um | `…\Windows Kits\10\Lib\<versión>\um\<arch>` |

Dos consecuencias útiles para leer el error:

- `msvcrt.lib` **no** viene del Windows SDK, viene del toolset MSVC. Si falta,
  el problema está en el toolset (o en `LIB`), aunque el SDK esté completo.
- El SDK y el toolset pueden ser de versiones distintas; lo que no puede es que
  `LIB` apunte a una versión que ya no está instalada.

## Diagnóstico

Desde una consola normal (no hace falta el prompt de VS, el script lo detecta):

```powershell
powershell -ExecutionPolicy Bypass -File tools/check-windows-toolchain.ps1
```

El script imprime el `link.exe` que se va a usar, la arquitectura, cada
biblioteca resuelta a través de `LIB` y las que no lo están. Para las que faltan
busca el fichero en las carpetas de Visual Studio y del SDK, y si lo encuentra
fuera del alcance de `LIB` imprime la línea exacta que lo arregla en esa consola.
Con `-Architecture x86|arm64` mira otra arquitectura y con `-NoSearch` se salta
la búsqueda (útil para guiones). El propio script tiene un smoke test
determinista —`tests/check-windows-toolchain-smoke.ps1`, que lo ejecuta sobre un
toolchain falso sin necesidad de Visual Studio— y el job de Windows del CI lo
corre.

También se puede mirar a mano:

```bat
where link
echo %LIB%
dir "C:\Program Files\Microsoft Visual Studio\18\Insiders\VC\Tools\MSVC\14.51.36231\lib\x64\msvcrt.lib"
dir "C:\Program Files (x86)\Windows Kits\10\Lib"
where /r "C:\Program Files" msvcrt.lib
```

Fíjate en tres variables del entorno, que el *Developer Command Prompt* rellena
al arrancar: `VCToolsInstallDir` y `WindowsSdkDir` (las versiones elegidas),
`WindowsSDKVersion` (la que se usará), `UniversalCRTSdkDir`/`UCRTVersion` (la
UCRT) y `LIB` (la lista de carpetas que ve el enlazador).

## Casos y remedios

### 1. Faltan componentes del toolchain

Es el caso más común. En el instalador de Visual Studio: **Modify** →
**Individual components** → marca el toolset x64/x86 (`MSVC v143 - VS 2022 C++
x64/x86 build tools`, `MSVC Build Tools for x64/x86` en VS 2026, o el *Preview*)
y un **Windows SDK** reciente. Si nada de eso aparece o el instalador cree que
ya está instalado, usa **Repair**.

### 2. `LIB` apunta a un toolset o a un SDK que ya no está

Si desinstalaste la versión que ese `LIB` nombra, las carpetas siguen en la
variable y el enlazador no encuentra nada. Cierra las consolas viejas y abre un
*Developer Command Prompt* nuevo: `VsDevCmd.bat`/`vcvarsall.bat` recalculan
`LIB` con lo instalado. Con `where /r` puedes comprobar en qué versión está el
`msvcrt.lib` que sí existe.

### 3. Hay más de un Visual Studio y se elige el que no toca

Para fijar el toolset de un VS concreto, arranca su prompt. Si prefieres un
`vcvarsall.bat` concreto:

```bat
"C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvarsall.bat" x64 -vcvars_ver=14.44
```

Los Visual Studio *Insiders* van por delante del canal estable: si el enlazador
de una versión Insiders falla y el estable funciona, cambiar de prompt es un
diagnóstico válido (y sirve como solución temporal).

### 4. El fichero existe pero está fuera de `LIB`

Añade su carpeta, para esa consola:

```bat
set LIB=C:\Program Files\Microsoft Visual Studio\18\Insiders\VC\Tools\MSVC\14.51.36231\lib\x64;%LIB%
```

```powershell
$env:LIB = "C:\Program Files\Microsoft Visual Studio\18\Insiders\VC\Tools\MSVC\14.51.36231\lib\x64;$env:LIB"
```

O de forma permanente para el proyecto, sin depender de `LIB`, en
`.cargo/config.toml`:

```toml
[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "link-arg=/LIBPATH:C:\\Program Files\\Microsoft Visual Studio\\18\\Insiders\\VC\\Tools\\MSVC\\14.51.36231\\lib\\x64"]
```

Es un parche de entorno, no del repositorio: `LIB` sigue siendo la forma normal
de trabajar en Windows. Úsalo para desbloquearte, no como configuración final.

### 5. Avisos de arquitectura

`LNK4272: library machine type 'x86' conflicts with target machine type
'x86_64'` significa que en `LIB` hay una carpeta de 32 bits delante de la de 64.
Comprueba la arquitectura del prompt (`-arch=x64`) y que la carpeta del toolset
que gana sea `lib\x64`; el script acepta `-Architecture x86|arm64` para mirar
otra.

### 6. Sin Visual Studio

El harness offline (`tools/offline-check/run.sh`) compila los tests con un
`rustc` suelto y **no usa `link.exe`**, así que sirve para validar el workspace
en entornos sin toolchain MSVC. Para desarrollo normal en Windows, instalar los
componentes de arriba es el camino corto; cambiar a `*-pc-windows-gnu` exige un
MinGW aparte y no es la combinación que comprueba el CI del proyecto.

## Comprobar que quedó bien

```powershell
rustc -vV
cargo build
cargo test --workspace
```

`cargo build -v` muestra la ruta real de `link.exe` y las rutas `/LIBPATH` que
recibe, que es la forma directa de ver qué se está usando. Con las bibliotecas
al alcance, `cargo build` compila todo el workspace, ejemplos incluidos.
