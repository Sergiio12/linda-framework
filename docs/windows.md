# Windows: qué instalar, dónde y cómo

Linda es un workspace de Rust con un frontend Angular. En Windows 10 u 11 (64
bits) necesita cuatro cosas: las **herramientas C++ de Visual Studio** (aportan
el enlazador y las bibliotecas del CRT), **Rust**, **Git** y **Node.js**. Esta
guía dice qué versión, dónde se instala cada una, cómo instalarla y cómo
comprobarlo; al final explica qué hacer cuando `cargo build` falla con

```text
LINK : fatal error LNK1104: no se puede abrir el archivo 'msvcrt.lib'
error: could not compile `serde_core` (build script) due to 1 previous error
```

Ese error no es del proyecto: sale en los *build scripts* de crates de terceros
(`proc-macro2`, `quote`, `serde`, `serde_core`) porque falta un componente de
Visual Studio. Suele aparecer en racimo, con `error: build failed, waiting for
other jobs to finish...`, porque esos *build scripts* se enlazan a la vez.

## Qué necesitas

| Pieza | Versión | Para qué | Dónde queda |
| --- | --- | --- | --- |
| Windows | 10 x64 (22H2) u 11 | — | — |
| Herramientas C++ de Visual Studio: los componentes **MSVC Build Tools for x64/x86 (Latest)** y **Windows 11 SDK** | **Build Tools de Visual Studio 2022** (recomendado) o Visual Studio 2026 | `link.exe`, `cl.exe`, `msvcrt.lib`, `ucrt.lib`, `kernel32.lib`… | Build Tools 2022: `C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools`; el IDE, en `C:\Program Files\Microsoft Visual Studio\<2022 o 18>\<edición>`; el SDK, en `C:\Program Files (x86)\Windows Kits\10`. `vswhere` da la ruta exacta |
| Rust con `rustup` | estable 1.88 o posterior, host `x86_64-pc-windows-msvc`, con `rustfmt` y `clippy` | compilar el workspace | `%USERPROFILE%\.cargo\bin` y `%USERPROFILE%\.rustup` |
| Git | cualquiera reciente | clonar y actualizar el repositorio | `C:\Program Files\Git` |
| Node.js | `^22.22.3`, `^24.15.0` o `>=26` | la aplicación Angular (`examples/petclinic-angular`) | `C:\Program Files\nodejs` |

Qué **no** necesitas: CMake, NASM, Perl, OpenSSL, Python, Docker ni el CLI de
Angular instalado globalmente. El adaptador SQLite compila SQLite desde C con
el `cl.exe` de MSVC, y las dependencias criptográficas (`ring`) publicadas en
crates.io traen los objetos ensamblados para Windows, así que no piden NASM ni
Perl. PostgreSQL y MySQL solo hacen falta si usas esos adaptadores.

La versión de Node es estricta: `examples/petclinic-angular/.npmrc` activa
`engine-strict`, así que con un Node más antiguo `npm ci` termina con
`EBADENGINE` en lugar de instalar. `.nvmrc` fija 22.22.3.

**Windows 10.** Las páginas de requisitos de Microsoft para Visual Studio 2022 y
2026 ya solo listan Windows 11 y Windows Server como sistemas compatibles:
Windows 10 dejó de recibir soporte en octubre de 2025 y esas páginas retiran un
sistema operativo cuando termina su ciclo. En la práctica las herramientas de
compilación se instalan y funcionan en Windows 10 22H2 (`winver` te dice la
versión), pero estás fuera del soporte de Microsoft: es una razón más para
preferir la edición estable y madura (Build Tools 2022) a una vista previa, y
para pasar a Windows 11 a medio plazo.

## Paso a paso en Windows 10

Abre **PowerShell**. Para el paso 1 hace falta ejecutarlo **como
administrador**. `winget` viene con Windows 10 reciente (paquete *App
Installer* de Microsoft Store); si `winget --version` no existe, usa los
enlaces de descarga manual de cada paso.

### 1. Visual Studio: el toolset MSVC y el Windows SDK

Es lo que falla en el error de arriba. `msvcrt.lib`, `vcruntime.lib` y
`oldnames.lib` salen del componente **MSVC Build Tools for x64/x86 (Latest)**
(ID `Microsoft.VisualStudio.Component.VC.Tools.x86.x64`), no del Windows SDK; el
SDK aporta `ucrt.lib` y las bibliotecas de Win32 (`kernel32.lib`…): componente
**Windows 11 SDK** (ID `Microsoft.VisualStudio.Component.Windows11SDK.26100`).

> **Trampa habitual.** En la carga de trabajo «Desktop development with C++»
> (ID `Microsoft.VisualStudio.Workload.VCTools` en Build Tools), el toolset
> `VC.Tools.x86.x64` y el SDK figuran como *recomendados*, no como
> *requeridos*. Por línea de comandos, `--add` instala solo lo requerido: si
> añades el workload sin `--includeRecommended` (o desmarcas esos dos en el
> instalador gráfico) no tendrás `msvcrt.lib`. Añade siempre los componentes por
> ID, como abajo.

**Recomendado en Windows 10: Build Tools de Visual Studio 2022.** Es el mismo
toolset y SDK que instala `rustup-init` (con Visual Studio 2022 Community), la
combinación que documenta `ring` como soportada en Windows, y una edición
estable que convive con cualquier otra instalación. En PowerShell como
administrador:

```powershell
winget install --id Microsoft.VisualStudio.2022.BuildTools --source winget --force --override "--wait --passive --norestart --addProductLang En-us --add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 --add Microsoft.VisualStudio.Component.Windows11SDK.26100"
```

Tarda unos minutos y descarga varios GB. `Microsoft.VisualStudio.BuildTools`
(sin `2022`) es Visual Studio 2026 y acepta los mismos componentes. Al terminar,
en el menú Inicio aparece la carpeta **Visual Studio 2022** con *Developer
PowerShell for VS 2022*: es la consola donde conviene compilar si hay más de una
instalación (ver «Dónde abrir cada consola»).

**Si ya tienes Visual Studio** (2022, 2026 o *Insiders*) y prefieres arreglarlo
en vez de instalar otro, añade los componentes a *esa* instalación. Primero
averigua su ruta:

```powershell
& "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -all -prerelease -products '*' -property installationPath
```

Y, con la ruta que salga, en PowerShell como administrador:

```powershell
& "C:\Program Files (x86)\Microsoft Visual Studio\Installer\setup.exe" modify `
    --installPath "C:\Program Files\Microsoft Visual Studio\18\Insiders" `
    --add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 `
    --add Microsoft.VisualStudio.Component.Windows11SDK.26100 `
    --addProductLang En-us `
    --passive --norestart
```

Si después sigue fallando, repara esa instalación y vuelve a ejecutar el
comando anterior:

```powershell
& "C:\Program Files (x86)\Microsoft Visual Studio\Installer\setup.exe" repair `
    --installPath "C:\Program Files\Microsoft Visual Studio\18\Insiders" --passive --norestart
```

**Con el instalador gráfico** (alternativa a la línea de comandos): descarga
[`vs_buildtools.exe` de 2022](https://aka.ms/vs/17/release/vs_buildtools.exe)
(sin IDE; la edición 2026 es
[`vs_buildtools.exe`](https://aka.ms/vs/stable/vs_buildtools.exe)) o
[`vs_community.exe`](https://aka.ms/vs/stable/vs_community.exe) (2026, con IDE) y,
en una instalación existente, abre *Visual Studio Installer* → **Modificar**.

1. Pestaña **Cargas de trabajo**: marca **Desarrollo para el escritorio con C++**
   (*Desktop development with C++*).
2. En el panel derecho, *Detalles de la instalación*, comprueba que siguen
   marcados **MSVC Build Tools for x64/x86 (Latest)** (en 2022, *MSVC v143 - VS
   2022 C++ x64/x86 build tools (Latest)*) y **Windows 11 SDK**. Si no aparecen,
   búscalos en la pestaña **Componentes individuales** por el nombre en inglés o
   por el número de versión del SDK.
3. Pestaña **Paquetes de idioma**: añade **English** además de Español. Los
   mensajes del enlazador saldrán en inglés, que es lo que conviene para
   buscarlos y para reportarlos; Rust lo recomienda en su guía.
4. **Instalar**/**Modificar**. Cuando termine, cierra todas las consolas y abre
   una nueva: las variables de entorno se calculan al arrancar la consola.

*Insiders* es el canal de vista previa de Visual Studio. Funciona, pero tiene la
versión más alta de la máquina, y `rustc` elige por versión: si queda a medio
instalar, gana a una estable sana (ver «Hay más de una instalación de Visual
Studio» más abajo).

### 2. Rust

```powershell
winget install --id Rustlang.Rustup
```

Abre una consola **nueva** (para que vea `%USERPROFILE%\.cargo\bin`) y comprueba:

```powershell
rustup default stable-x86_64-pc-windows-msvc
rustc -vV
rustup component add rustfmt clippy
```

`rustc -vV` debe decir `host: x86_64-pc-windows-msvc`. `rustfmt` y `clippy` ya
vienen en el perfil por defecto; `install.ps1` ejecuta `cargo fmt` y
`cargo clippy`. Instalación manual: <https://rustup.rs>, `rustup-init.exe`,
opción 1 (instalación estándar). Si no hay Visual Studio, `rustup-init` se
ofrece a instalar Visual Studio Community, que no es gratuito para cualquier uso
(consulta su licencia).

### 3. Git

```powershell
winget install --id Git.Git
```

### 4. Node.js

```powershell
winget install --id OpenJS.NodeJS.LTS
node --version
```

`node --version` tiene que cumplir `^22.22.3 || ^24.15.0 || >=26` (la versión LTS
actual de winget es la 24). Con un Node más antiguo, actualízalo: `npm ci`
fallará si no. Instalación manual: <https://nodejs.org>.

### 5. Clonar y comprobar

```powershell
git clone https://github.com/Sergiio12/linda-framework.git
cd linda-framework
powershell -ExecutionPolicy Bypass -File tools\check-windows-toolchain.ps1
```

El comprobador dice qué toolset y qué SDK va a usar `rustc`, si falta alguna de
las bibliotecas y, en ese caso, imprime el comando que lo arregla. Debe terminar
con `Result: the toolchain resolves every library rustc asks for.` Después, para
el backend en Rust:

```powershell
cargo build
cargo test --workspace
```

`install.ps1` hace todo lo anterior y más (formato, Clippy, instala `cargo-linda`
y compila la demo); ejecuta el comprobador antes de empezar y se detiene si
falla. Un Windows 10 de fábrica tiene la política de ejecución `Restricted` y
rechaza `.\install.ps1`; omítela solo para ese proceso:

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

`-SkipToolchainCheck` (o `LINDA_SKIP_TOOLCHAIN_CHECK=1`) salta el comprobador
para quien enlace de otra forma, y los smoke tests lo usan porque simulan el
compilador y no enlazan nada. `cargo-linda` queda en
`%USERPROFILE%\.cargo\bin\cargo-linda.exe` y se invoca como `cargo linda`.

Y para el frontend Angular:

```powershell
cd examples\petclinic-angular
npm ci
npm run preview:api    # en otra terminal: backend de prueba en el puerto 8080
npm start              # el dashboard en el puerto 4200
```

## Solo la CLI, sin toolchain

Si lo que quieres es `cargo linda` —generar proyectos, arrancar el Initializr— y
no compilar el framework, la release trae el binario ya compilado y no necesitas
ni Rust ni Visual Studio:

```powershell
irm https://raw.githubusercontent.com/Sergiio12/linda-framework/main/install-release.ps1 | iex
```

Descarga el archivo `linda-<versión>-x86_64-pc-windows-msvc.zip`, **comprueba su
SHA-256** contra el publicado al lado y copia `cargo-linda.exe` en
`%USERPROFILE%\.cargo\bin`, añadiéndolo al `Path` del usuario si no estaba (abre
una terminal nueva después). Si el checksum no cuadra, no instala nada y falla
diciendo por qué. Parámetros útiles: `-Version 0.1.0` para fijar una versión,
`-InstallDir C:\tools\linda` para otro destino, `-NoPathUpdate` para no tocar el
`Path`, y `-ArchivePath .\linda-0.1.0-x86_64-pc-windows-msvc.zip` para instalar
desde un archivo ya descargado (sin red) cuando lleve su `.sha256` al lado o le
pases `-Checksum`.

Los proyectos que genere son aplicaciones Rust: **para compilarlos sí hace falta
Rust** (y, con SQLite, el compilador C; ver «[Qué necesitas](#qué-necesitas)»).
`install-release.ps1` también funciona en Windows PowerShell 5.1, no solo en
`pwsh`.

Para construir ese archivo en tu propia máquina, desde el checkout:

```powershell
cargo build --release -p cargo-linda
.\tools\package-release.ps1 -Tag v0.1.0
```

`package-release.ps1` compila (o reutiliza lo compilado con `-SkipBuild`), arma el
`.zip` con su `.sha256` y **verifica el resultado** abriendo el archivo y
ejecutando el binario que contiene antes de darlo por bueno. Es el equivalente
para Windows de `tools/package-release.sh`, que además produce el `.tar.gz`.

## Dónde abrir cada consola

Cualquier PowerShell o `cmd` nuevo sirve para `cargo`, `install.ps1` y `npm`: no
hace falta abrir el *Developer Command Prompt*. Lo que hace `rustc` para
encontrar el enlazador (está en el código de `cc-rs`, el crate que usa) depende
de la consola:

| Consola | Qué hace `rustc` |
| --- | --- |
| *Developer Command Prompt* o *Developer PowerShell* (definen `VCINSTALLDIR`) | Usa el `PATH` y el `LIB` que hereda, **tal cual**. Si ese `LIB` está obsoleto, el build falla aunque la instalación esté bien. |
| Cualquier otra (PowerShell, `cmd`, Terminal) | **Ignora `LIB`**: enumera las instalaciones de Visual Studio, toma la de versión más alta que tenga `link.exe` (sin mirar si le faltan bibliotecas), su toolset por defecto (`VC\Auxiliary\Build\Microsoft.VCToolsVersion.default.txt`), la `ucrt` más nueva del SDK y el SDK más nuevo que tenga `um\x64\kernel32.lib`. |

De ahí salen tres consejos:

- Si falla en un *Developer prompt*, prueba en una consola normal: puede que el
  `LIB` heredado sea lo que está mal y no la instalación.
- Si hay varias instalaciones (por ejemplo Build Tools 2022 y un VS 2026
  *Insiders*), la consola normal usa la de versión más alta. Para no depender de
  esa elección, compila desde el *Developer PowerShell* de la que quieres:
  *Developer PowerShell for VS 2022* en el menú Inicio. Define `VCINSTALLDIR`, así
  que `rustc` usa esa instalación y no mira las demás.
- Un *Developer prompt* abierto antes de instalar o reparar componentes conserva
  el entorno viejo: ciérralo y abre uno nuevo.

## Si `cargo build` falla con `LNK1104`

Ejecuta el comprobador desde la raíz del repositorio. Funciona desde cualquier
consola y repite la elección de `rustc` de la tabla anterior:

```powershell
powershell -ExecutionPolicy Bypass -File tools\check-windows-toolchain.ps1
```

Imprime las instalaciones de Visual Studio que ve (la que `rustc` elegirá va
marcada con `>`), el toolset por defecto de cada una con lo que le falta, los
SDK, y cada biblioteca resuelta o no. Si falta algo termina con el comando
exacto: un `setup.exe modify` para la instalación afectada, o el `winget` de
arriba si no hay ninguna. Ejemplo (ilustrativo) de una instalación a medias:

```text
Visual Studio installations (rustc takes the newest one that has a link.exe; > marks it):
  > Visual Studio Community 2026 Insiders  18.x  [preview]
      C:\Program Files\Microsoft Visual Studio\18\Insiders
      toolset 14.51.36231: link.exe present; missing msvcrt.lib, vcruntime.lib, oldnames.lib
  FAIL  msvcrt.lib  not found in any of the folders above  (MSVC toolset)
```

Parámetros útiles: `-ToolchainOnly` (omite las comprobaciones de Rust, Git y
Node.js), `-Architecture x86|arm64`, `-VisualStudioRoot`, `-WindowsKitsRoot` y
`-VsWherePath` (los tres últimos los usa el smoke test para analizar una
máquina falsa). Sin `-ToolchainOnly`, comprueba además `rustc` (1.88 o
posterior, host MSVC, `rustfmt` y `clippy`), Git y Node.js, y avisa con el
comando de `winget` de lo que falte.

### Hay más de una instalación de Visual Studio

`rustc` toma la de versión más alta que tenga `link.exe`, **sin comprobar que
estén sus bibliotecas**. Una instalación *Insiders* o a medias que sea la más
nueva gana a una estable sana y falla con `LNK1104: msvcrt.lib`, aunque
instales después otra buena. Salidas, de la más robusta a la más frágil:

1. Compilar desde el *Developer PowerShell* de la instalación sana (por ejemplo
   *Developer PowerShell for VS 2022*): define `VCINSTALLDIR` y `rustc` usa esa
   instalación sin mirar las demás.
2. Repararla o completarla con el `setup.exe modify` de arriba.
3. Quitarla desde *Visual Studio Installer* si ya no la usas.
4. En una consola normal, forzar el toolset de la sana con la versión de su
   `VC\Tools\MSVC\<versión>`: `rustc` solo considera las instalaciones que
   tienen esa versión exacta.

   ```powershell
   $env:VCToolsVersion = "14.44.35207"   # la versión de la instalación sana
   cargo build
   ```

   No sirve en un *Developer prompt* ni si las dos instalaciones tienen esa
   misma versión de toolset.

### El `LIB` de la consola es lo que está mal

En un *Developer prompt* con instalación completa, el comprobador lo dice
(`this prompt is what is wrong`) e imprime el `LIB` correcto:

```bat
set LIB=<toolset>\lib\x64;<SDK>\Lib\<versión>\ucrt\x64;<SDK>\Lib\<versión>\um\x64;%LIB%
```

La salida más simple es abrir una consola normal o un *Developer PowerShell*
nuevo (`VsDevCmd.bat` recalcula `LIB` con lo que haya instalado).

### El fichero existe pero está fuera del alcance

Si localizas a mano la biblioteca en una carpeta que `rustc` no usa (`where /r
"C:\Program Files" msvcrt.lib`) y no quieres reinstalar, añade esa carpeta de
forma permanente para el proyecto, sin depender de `LIB`, en
`.cargo/config.toml`:

```toml
[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "link-arg=/LIBPATH:C:\\Program Files\\Microsoft Visual Studio\\18\\Insiders\\VC\\Tools\\MSVC\\14.51.36231\\lib\\x64"]
```

Es un parche de entorno, no del repositorio: úsalo para desbloquearte, no como
configuración final.

### Avisos de arquitectura

`LNK4272: library machine type 'x86' conflicts with target machine type 'x86_64'`
significa que hay una carpeta de 32 bits delante de la de 64 en `LIB`. Abre el
prompt de x64 (`-arch=x64`) y comprueba con `-Architecture x64`; el script
avisa si `VSCMD_ARG_TGT_ARCH` no coincide con la arquitectura revisada.

### `link: extra operand`

Si `where link` apunta a `…\Git\usr\bin\link.exe`, es el `link` de Unix de Git
y no el enlazador de MSVC. Quita esa carpeta del principio del `PATH`.

### Sin Visual Studio

El harness offline (`tools/offline-check/run.sh`) compila los tests con un
`rustc` suelto y **no usa `link.exe`**, así que sirve para validar el workspace
sin toolchain MSVC. Para desarrollo normal en Windows, instalar los componentes
de arriba es el camino corto; cambiar a `*-pc-windows-gnu` exige un MinGW aparte
y no es la combinación que comprueba el CI del proyecto.

## Referencia: de dónde sale cada biblioteca

`rustc` no pasa rutas de bibliotecas: pasa nombres, y el enlazador los busca en
`LIB`. Estas son las que pide al enlazar un binario con `std`:

| Biblioteca | La aporta | Carpeta habitual |
| --- | --- | --- |
| `msvcrt.lib`, `vcruntime.lib`, `oldnames.lib` | Toolset MSVC (`VC.Tools.x86.x64`) | `…\VC\Tools\MSVC\<versión>\lib\<arch>` |
| `ucrt.lib` (o `libucrt.lib`) | Windows SDK, UCRT | `…\Windows Kits\10\Lib\<versión>\ucrt\<arch>` |
| `kernel32.lib`, `userenv.lib`, `ws2_32.lib`, `ntdll.lib`, `dbghelp.lib` | Windows SDK, um | `…\Windows Kits\10\Lib\<versión>\um\<arch>` |

Dos consecuencias útiles para leer el error: `msvcrt.lib` **no** viene del
Windows SDK, así que si falta el problema está en el toolset (o en `LIB`) aunque
el SDK esté completo; y el SDK y el toolset pueden ser de versiones distintas.

### Comprobaciones a mano

```bat
"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -all -prerelease -products * -format text
"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -all -prerelease -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
dir "C:\Program Files\Microsoft Visual Studio\18\Insiders\VC\Tools\MSVC\14.51.36231\lib\x64\msvcrt.lib"
dir "C:\Program Files (x86)\Windows Kits\10\Lib"
```

El primero lista las instalaciones con su versión y `isComplete`; el segundo,
solo las que tienen el toolset: la tuya debe aparecer. Con `cargo build -v`
se ve la ruta real de `link.exe` y las rutas `/LIBPATH` que recibe.

### Instalación local sin acceso a GitHub

`install-release.ps1 -ArchivePath .\linda-0.1.0-x86_64-pc-windows-msvc.zip`
no consulta la última release: basta con conservar el `.sha256` junto al ZIP.
`-Version 0.1.0` es opcional en modo local; si se indica, el binario debe
reportar esa versión. El instalador exige un único `cargo-linda.exe` y prueba
su identidad con `--version` antes de sustituir una instalación existente.
El SHA-256 comprueba integridad, no autenticidad: usa archivos y checksums de
una fuente de confianza. No ejecutes archivos de terceros desconocidos.

### Integración con Servicios, Firewall y Visor de Eventos de Windows 10

- **Señales nativas de apagado elegante (`WebApplication`)**: en Windows 10 el servidor web escucha simultáneamente `ctrl_c`, `ctrl_break`, `ctrl_close` y `ctrl_shutdown` (`tokio::signal::windows`), drenando conexiones activas y cerrando limpiamente archivos SQLite WAL al cerrar la ventana de consola o detener una Tarea Programada / Servicio de Windows.
- **Script operativo `scripts/windows10-service.ps1`**: generado con `cargo linda generate infra`, registra tareas de arranque (`Register-ScheduledTask` bajo `NT AUTHORITY\SYSTEM`) y reglas entrantes en Windows Defender Firewall (`New-NetFirewallRule`) conservando codificación 100 % ASCII para Windows PowerShell 5.1.
- **Visor de Eventos (`WindowsEventLogEntry`)**: `linda_core::structured_log::WindowsEventLogEntry` integra los eventos de aplicación con `eventcreate.exe` y `Write-EventLog` (`Event Viewer -> Windows Logs -> Application`) redactando credenciales SQL/ADO.NET antes de persistirlas.
- **Named Pipes Win32 (`LocalIpcEndpoint`), volcados WER (`Windows10WerLocalDumpConfig`), Servicio SCM (`Windows10ScmServicePlan`), Firewall Defender (`Windows10FirewallRulePlan`), Sandboxes Job Object (`Windows10JobObjectLimitPlan`), Bóveda DPAPI (`Windows10DpapiSecretVaultPlan`), Credential Manager (`Windows10CredentialManagerPlan`), Trazas ETW (`Windows10EtwTraceSessionPlan`) y Programador de Tareas (`Windows10TaskSchedulerPlan`)**: `linda_core::windows_ipc::LocalIpcEndpoint` valida identificadores contra nombres reservados DOS de Windows 10 (`CON`, `PRN`, `AUX`, `NUL`, `COM1..9`, `LPT1..9`) y límite de `256` caracteres (`\\.\pipe\<nombre>`), generando clientes C#/.NET y Windows PowerShell 5.1; `Windows10WerLocalDumpConfig` configura `WER LocalDumps` para minidumps `.dmp`; `Windows10ScmServicePlan` registra el binario en `sc.exe` con inicio `delayed-auto` y auto-recuperación ante caídas; `Windows10FirewallRulePlan` genera scripts PowerShell 5.1 ASCII-safe (`New-NetFirewallRule`) para los perfiles `Domain,Private`; `Windows10JobObjectLimitPlan` genera un *sandbox* P/Invoke Win32 (`CreateJobObjectW` con `KILL_ON_JOB_CLOSE`, techo de memoria y CPU); `Windows10DpapiSecretVaultPlan` cifra y descifra secretos en reposo con **Windows 10 DPAPI** (`ProtectedData`); `Windows10CredentialManagerPlan` gestiona credenciales nativas en el **Administrador de Credenciales de Windows 10** (`Advapi32.dll` `CredWriteW`/`CredDeleteW` con `Marshal::ZeroFreeCoTaskMemUnicode`); `Windows10EtwTraceSessionPlan` orquesta sesiones circulares `.etl` de **Event Tracing for Windows (`logman.exe`)**; `Windows10TaskSchedulerPlan` registra tareas periódicas de mantenimiento en el **Programador de Tareas de Windows 10 (`Register-ScheduledTask`)** con protección anti-solapamiento `IgnoreNew` y tolerancia a batería; y `Windows10PerfCounterPlan` crea categorías personalizadas en el **Monitor de Rendimiento de Windows 10 (`PerformanceCounterCategory` / `typeperf.exe`)** para telemetría en vivo sin agentes de terceros, mientras que `Windows10RegistryConfigPlan` aprovisiona claves corporativas en el **Registro de Windows 10 (`HKLM:\SOFTWARE\<Vendor>\<App>`)** endureciendo las ACLs con `RegistryAccessRule` exclusivamente para `NT AUTHORITY\SYSTEM` y `BUILTIN\Administrators`, y `Windows10TcpScalabilityPlan` elimina el agotamiento de puertos efímeros bajo alta concurrencia ajustando `netsh int ipv4/ipv6 set dynamicport tcp`, `TcpTimedWaitDelay`, `MaxUserPort` y **Receive-Side Scaling (`Enable-NetAdapterRss`)** con soporte reversible `-Action Rollback`, y `Windows10NumaAffinityPlan` inspecciona nodos `Win32_NumaNode` y fija la máscara `ProcessorAffinity` (`[IntPtr]0x...`) y `PriorityClass` del proceso en estaciones y servidores **Windows 10** multinúcleo para minimizar latencia de caché L3 y saltos entre sockets, mientras que `Windows10SharedMemoryRingPlan` aprovisiona regiones IPC en memoria compartida alineadas a página de 4 KiB (`System.IO.MemoryMappedFiles.MemoryMappedFile` `Local\LindaMmf_<canal>`) sincronizadas con `Mutex` con nombre Win32 (`Local\LindaMtx_<canal>`) para telemetría e intercambio local de ultra-baja latencia sin copias de red, y `Windows10HttpSysUrlAclPlan` automatiza el aprovisionamiento sin privilegios de Administrador en el motor HTTP de modo kernel **Windows 10 `HTTP.sys`** (`netsh http add urlacl` para cuentas de servicio de privilegio mínimo y vinculación TLS `netsh http add sslcert` validando huellas SHA-1 de 40 dígitos hexadecimales y reversión limpia `-Action Rollback`), mientras que `Windows10QosTrafficPolicyPlan` configura políticas de priorización de paquetes en el planificador QoS del kernel de **Windows 10 (`New-NetQosPolicy`)** marcando el tráfico crítico de plano de control/Raft con código **RFC 2474 `DSCP 46` (Expedited Forwarding)** y límite opcional de ancho de banda (`-ThrottleRateActionBitsPerSecond`) con reversión `-Action Rollback` (`Remove-NetQosPolicy`), y `Windows10NtfsStorageTuningPlan` pre-asigna segmentos WAL dispersos/contiguos alineados a clúster de 4 KiB en **Windows 10 NTFS (`fsutil file createnew` + `fsutil sparse setflag`)** desactivando marcas `LastAccess` y nombres cortos 8.3 heredados (`fsutil behavior set disablelastaccess 1`, `fsutil 8dot3name`) con reversión `-Action Rollback`, mientras que `Windows10WinsockLoopbackFastPathPlan` genera el wrapper P/Invoke C# / WinSock2 `WSAIoctl` para activar **`SIO_LOOPBACK_FAST_PATH` (`0x98000010`)**, `TCP_NODELAY` y `SO_EXCLUSIVEADDRUSE` en sockets locales de **Windows 10** evitando las colas completas de la pila TCP/IP entre sidecars, proxies inversos y workers en el mismo host, y `Windows10DirectStorageIoRingPlan` verifica la alineación física de sectores NVMe (`fsutil fsinfo ntfsinfo`, `512..=65536` bytes potencia de dos) para E/S asíncrona DMA sin búfer en **Windows 10 (`FILE_FLAG_NO_BUFFERING | FILE_FLAG_OVERLAPPED | FILE_FLAG_WRITE_THROUGH`)** evitando copias intermedias del Cache Manager en motores LSM SSTable y WAL, mientras que `Windows10LargePagesWorkingSetPlan` alinea arenas HNSW/caché a páginas enormes TLB de `2 MiB` en **Windows 10 (`VirtualAlloc` con `MEM_LARGE_PAGES` + `GetLargePageMinimum` + verificación `SeLockMemoryPrivilege`)** reduciendo drásticamente los fallos de TLB bajo recorridos aleatorios de grafos en memoria, y `Windows10RegisteredIoPlan` pre-fija *slabs* alineados a `64 KiB` para **Windows 10 `WinSock2` Registered I/O (`RIO`: `WSA_FLAG_REGISTERED_IO` `0x100` + `SIO_GET_MULTIPLE_EXTENSION_FUNCTION_POINTER` `0xC8000024` + `RIOCreateRequestQueue` / `RIODequeueCompletion`)** eliminando el bloqueo por paquete de páginas en kernel bajo ráfagas de millones de mensajes RPC/gossip por segundo, mientras que `Windows10ThreadPoolIoCompletionPlan` configura el **ThreadPool nativo de kernel de Windows 10 (`TP_IO`: `CreateThreadpoolIo` + `SetFileCompletionNotificationModes` con `FILE_SKIP_COMPLETION_PORT_ON_SUCCESS | FILE_SKIP_SET_EVENT_ON_HANDLE = 0x03`)** evitando el encolado redundante de paquetes IOCP cuando las lecturas asíncronas de sockets o NVMe se completan síncronamente en caché de espacio de usuario, y `Windows10WaitOnAddressFutexPlan` orquesta primitivas **Futex en espacio de usuario basadas en dirección de memoria en Windows 10 (`API-MS-Win-Core-Synch-l1-2-0.dll`: `WaitOnAddress` + `WakeByAddressSingle` + `WakeByAddressAll`)** sobre palabras atómicas de `1`, `2`, `4` u `8` bytes sin asignar identificadores `HANDLE` de objetos de kernel Win32, mientras que `Windows10Smb3DirectRdmaStoragePlan` aprovisiona almacenamiento en red de baja latencia sobre **Windows 10 `SMB 3.1.1` Multichannel + SMB Direct `RDMA` (`RoCEv2` / `iWARP`, `EnableMultiChannel`, `ConnectionCountPerRssNetworkInterface` y cifrado de cable `AES-128-GCM`)** para volúmenes compartidos de instantáneas LSM SSTable, bandas Reed-Solomon y respaldos WAL con reversión limpia `-Action Rollback`, y `Windows10ProcessorGroupIdealCpuPlan` supera la barrera clásica de `64` procesadores lógicos (`Group 0`) en estaciones **Windows 10 Pro for Workstations / Enterprise** (AMD Threadripper / EPYC, Intel Xeon dual-socket de hasta `2048` hilos) distribuyendo determinísticamente los *workers* Tokio a través de todos los **Processor Groups** y nodos NUMA mediante **`kernel32.dll` (`GetActiveProcessorGroupCount`, `SetThreadGroupAffinity` + `GROUP_AFFINITY` y `SetThreadIdealProcessorEx` + `PROCESSOR_NUMBER`)**, mientras que `Windows10FibersUmsCooperativePlan` dimensiona *pools* cooperativos *shard-per-core* de corrutinas con pila en espacio de usuario **Windows 10 Win32 Fibers (`ConvertThreadToFiberEx` + `CreateFiberEx` con `FIBER_FLAG_FLOAT_SWITCH`)** validando alineación de páginas NT de `4 KiB` (`dwStackCommitSize`) y granularidad de reserva de `64 KiB` (`dwStackReserveSize`) con cero cambios de contexto de kernel, y `Windows10VirtualMemoryPrefetchPlan` optimiza el arranque en caliente y la huella RSS nativa en **Windows 10 (`kernel32.dll!PrefetchVirtualMemory` sobre rangos `WIN32_MEMORY_RANGE_ENTRY` + `DiscardVirtualMemory` para reclamar páginas ociosas sin coste de borrado a cero)** superando el arranque en frío de la JVM y las soluciones `CRaC`/`CRIU` exclusivas de Linux, mientras que `Windows10HighResWaitableTimerPlan` elimina el clásico *jitter* de reloj de `15.625 ms` (`64 Hz`) de `Thread.sleep` / `ScheduledExecutorService` en la JVM sobre **Windows 10 RS4+ (`kernel32.dll!CreateWaitableTimerExW` con `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION = 0x00000002`, `SetWaitableTimerEx`, `ntdll.dll!NtQueryTimerResolution` y priorización de hilos `Avrt.dll!AvSetMmThreadCharacteristicsW` MMCSS)**, y `Windows10CpuSetEcoQosPlan` aísla los trabajadores HTTP críticos (`HighQoS`) de la indexación RAG y compactación en segundo plano (`EcoQoS`) mediante **`kernel32.dll!SetProcessDefaultCpuSets` y `SetThreadInformation(ThreadPowerThrottling)` con `THREAD_POWER_THROTTLING_EXECUTION_SPEED = 0x1` en Windows 10 RS3+**, mientras que `Windows10PerCoreSocketShardingPlan` elimina la contención de colas de escucha TCP/UDP y los rebotes de caché L1/L2 entre núcleos en pasarelas reactivas sobre **Windows 10 RS5+ (`Ws2_32.dll!WSAIoctl` con `SIO_CPU_AFFINITY = 0x9800_0015`, `SIO_QUERY_RSS_SCALABILITY_INFO = 0x4800_0015`, `SO_EXCLUSIVEADDRUSE` y alineación RSS 1:1 con colas NIC `Set-NetAdapterRss`)**, y `Windows10NamedPipeSddlSecurityPlan` blinda los canales IPC locales en **Windows 10 (`CreateNamedPipeW` con `PIPE_REJECT_REMOTE_CLIENTS = 0x0000_0008`, `FILE_FLAG_FIRST_PIPE_INSTANCE`, descriptor SDDL `D:PAI(D;;GA;;;AN)(D;;GA;;;NU)...S:(ML;;NW;;;HI)` con Mandatory Integrity Control y protección cliente anti-escalada de tokens `SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION = 0x0011_0000`)**, mientras que `Windows10WfpCalloutLoopbackIsolationPlan` aplica micro-segmentación Zero-Trust en modo kernel sobre el tráfico `127.0.0.1:<puerto>` en **Windows 10 (`FWPUCLNT.DLL!FwpmEngineOpen0`, `FwpmAppIdFromFileName0` y `FwpmFilterAdd0` en la capa `FWPM_LAYER_ALE_AUTH_CONNECT_V4` con `FWP_ACTION_PERMIT = 0x0000_1002` exclusivo para el binario firmado autorizado y `FWP_ACTION_BLOCK = 0x0000_1001` para cualquier otro proceso no confiable del host)**, y `Windows10DpapiCngTpmSealPlan` sella secretos maestros `{cipher}` contra hardware en **Windows 10 (`Crypt32.dll!CryptProtectData` / `CryptUnprotectData` con `CRYPTPROTECT_LOCAL_MACHINE | CRYPTPROTECT_UI_FORBIDDEN = 0x0000_0005`, `SecureZeroMemory` tras descifrar en RAM y contenedor no exportable `Ncrypt.dll!NCryptCreatePersistedKey` sobre `Microsoft Platform Crypto Provider` respaldado por TPM 2.0)**, mientras que `Windows10SspiKerberosSpnegoPlan` integra el SSO corporativo **Active Directory Kerberos v5 / SPNEGO (`Negotiate`)** directamente contra la interfaz nativa **`Secur32.dll!AcquireCredentialsHandleW` + `AcceptSecurityContext` en Windows 10** exigiendo autenticación mutua y anti-replay (`ASC_REQ_MUTUAL_AUTH | ASC_REQ_REPLAY_DETECT | ASC_REQ_SEQUENCE_DETECT = 0x0000_000E`) junto con **Extended Protection for Authentication (`EPA`: `SECBUFFER_CHANNEL_BINDINGS = 14`, token `tls-server-end-point:<sha256>`)** sin ficheros JVM `krb5.conf` ni módulos `Krb5LoginModule`, y `Windows10CetAcgMitigationPlan` activa mitigaciones de hardware y kernel exclusivas para binarios nativos AOT en **Windows 10 2004+ (`kernel32.dll!SetProcessMitigationPolicy`: `ProcessUserShadowStackPolicy = 15` para **Intel CET / AMD Shadow Stack** anti-ROP, `ProcessDynamicCodePolicy = 2` **Arbitrary Code Guard `ACG`** bloqueando asignación de páginas `RWX`/`VirtualProtect` imposible en procesos JVM con JIT, y `ProcessSystemCallDisablePolicy = 9` bloqueando syscalls gráficas `Win32k.sys`)**, mientras que `Windows10CngVbsKeyIsolationPlan` aísla las claves privadas raíz post-cuánticas y de firma dentro del Mundo Seguro `VTL1` (`LsaIso.exe` **Credential Guard / Key Guard**) en **Windows 10 Enterprise / Pro (`Ncrypt.dll!NCryptCreatePersistedKey` con `NCRYPT_USE_VIRTUAL_ISOLATION_FLAG = 0x00020000` + `NCRYPT_EXPORT_POLICY_PROPERTY = 0x00000000`)** impidiendo que cualquier volcado de memoria de `lsass.exe` en `VTL0` extraiga material criptográfico, y `Windows10AppContainerLpacSandboxPlan` confina trabajadores de decodificación binaria no confiable (`ISO 8583`, `Diameter`, `OCPP`, `GOOSE`) en un **Less Privileged AppContainer (`LPAC`) de Windows 10 RS2+ (`userenv.dll!CreateAppContainerProfile` / `DeriveAppContainerSidFromAppContainerName` + `PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES = 0x00020009` + `PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY = 0x00020012` con `PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT = 0x1`)** revocando el SID implícito `ALL APPLICATION PACKAGES` (`S-1-15-2-1`) para aislamiento Zero-Trust sin sobrecarga de hipervisor, mientras que `Windows10PtpHardwareTimestampingPlan` activa el sellado de tiempo hardware **IEEE 1588v2 PTP** en nanosegundos directamente sobre el reloj físico **`PHC` (`Physical Hardware Clock`)** de la tarjeta de red en **Windows 10 RS5+ / 1809+ (`Ws2_32.dll!WSAIoctl` con `SIO_TIMESTAMPING = 0x980000EB`, `TIMESTAMPING_CONFIG` con `TIMESTAMPING_FLAG_RX | TIMESTAMPING_FLAG_TX = 0x00000003` y `WSARecvMsg` en el puerto de eventos UDP `319`)** eliminando la fluctuación de interrupciones de la pila de red para fronthaul **5G Open RAN (`ITU-T G.8275.1` $\le 1.5\ \mu\text{s}$)**, trading bursátil y telemetría aeroespacial, y `Windows10MmcssPacketQosDscpPlan` garantiza latencia de planificación determinista sin pausas GC para lazos de control robótico **ROS 2 / DDS-RTPS (`1 kHz`)** y pasarelas bursátiles **FIX SBE / ITCH** en **Windows 10 (`Avrt.dll!AvSetMmThreadCharacteristicsW` + `AvSetMmThreadPriority` con `AVRT_PRIORITY_CRITICAL = 2` en el Multimedia Class Scheduler Service junto con `QOS2.dll!QOSCreateHandle` / `QOSAddSocketToFlow` y `New-NetQosPolicy` marcando tramas UDP/TCP con `DSCP 46` Expedited Forwarding)**, mientras que `Windows10EtwKernelPmcTracePlan` orquesta sesiones circulares no bloqueantes en memoria RAM de **Event Tracing for Windows (`ETW`: `Advapi32.dll!StartTraceW` con `EVENT_TRACE_BUFFERING_MODE = 0x00000400`)** combinadas con muestreo de **Performance Monitoring Counters (`PMC`)** del procesador mediante **`TraceSetInformation(TracePmcCounterListInfo = 24)` en Windows 10 RS5+** para telemetría diagnóstica de cero E/S de disco en pasarelas médicas PACS `DICOM`, controladores `BACnet/Matter` y motores de experimentación causal, y `Windows10LowLatencyNicTsnTuningPlan` elimina la fluctuación de recepción/transmisión UDP y los falsos errores `WSAECONNRESET` en buses de campo deterministas **EtherCAT / PROFINET RT / IEEE 802.1Qbv TSN** y telemetría marítima **ITU-R M.1371 AIS** sobre **Windows 10 (`Ws2_32.dll!WSAIoctl` con `SIO_UDP_CONNRESET = 0x9800000C`, resolución de temporizador de kernel `ntdll.dll!NtSetTimerResolution` a `500 us` (`5000` unidades de `100 ns`), desactivación de coalescencia NDIS `Disable-NetAdapterRsc` y desactivación de `*InterruptModeration` en el adaptador físico)**, mientras que `Windows10Direct3D11HardwareVideoDxgiPlan` habilita la decodificación/codificación de vídeo por hardware **Direct3D 11 (`d3d11.dll!D3D11CreateDevice` con `D3D11_CREATE_DEVICE_VIDEO_SUPPORT = 0x00000800` + `ID3D11VideoContext`)**, la presentación sin bloqueo de CPU **`DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT` (`0x00000040` + `IDXGISwapChain2::GetFrameLatencyWaitableObject`)** y la verificación de **Hardware-Accelerated GPU Scheduling (`WDDM 2.7` `HwSchMode = 2` en `HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers`)** en **Windows 10 2004+** para ingesta y monitorización broadcast `SMPTE ST 2110` `4K60/8K` sin pausas GC, y `Windows10HyperVEnclaveSocketHvsockPlan` habilita el transporte IPC directo sin pila TCP/IP **`AF_HYPERV` (`socket(34, SOCK_STREAM, HV_PROTOCOL_RAW = 1)` sobre `SOCKADDR_HV` + `setsockopt(HV_PROTOCOL_RAW, HVSOCKET_HIGH_VTL = 8)`)** combinado con enclaves de memoria aislada por hipervisor **`Vertdll.dll!CreateEnclave` (`ENCLAVE_TYPE_VBS = 0x00000010` en `VTL1`)** en **Windows 10 Enterprise / Pro RS5+ (`1809+`)** para verificación de pruebas de conocimiento cero `Pedersen`, desencapsulado de privacidad `3GPP 5G SUCI` y custodia `IVMS101` sin exposición a `VTL0`, mientras que `Windows10NvmeProtocolCommandPassthroughPlan` habilita la telemetría SMART/Health de controladoras **NVMe 1.4/2.0 (`Log Page 0x02`, `512 B`)** mediante **`IOCTL_STORAGE_PROTOCOL_COMMAND` (`0x002DD380`, `StorageProtocolTypeNvme = 3`)** sobre el controlador de bandeja de entrada **`StorNVMe.sys`** combinada con descriptores de volcado directo sin caché de páginas **`FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH` (`0xC0000000`)** alineados a sector físico de `4096 B` en **Windows 10 RS3+** para compactación columnar `Apache Arrow / Parquet / Iceberg v2` sin contaminación de RAM ni pausas GC, y `Windows10NetworkDirectNdkpiRdmaPlan` habilita los pares de colas `RDMA` en espacio de usuario **NetworkDirect v2 (`NDv2` / `NDKPI` sobre `ndproxy.sys`: `IND2Adapter`, `IND2MemoryRegion` e `IND2QueuePair` con `ND_ADAPTER_FLAG_IN_ORDER_DMA_SUPPORTED = 0x00000001`)** sobre **`RoCEv2` (`UDP/4791`)** con **IEEE 802.1Qbb Priority Flow Control (`PFC Priority 3`) + `ECN DCTCP`** en **Windows 10 Pro for Workstations / Enterprise** para replicación `NVMe-oF` y acceso remoto a memoria escalonada `CXL 3.0` sin paso por la pila TCP/IP ni pausas GC, mientras que `Windows10MsQuicSchannelKernelOffloadPlan` habilita el motor nativo **`MsQuic` (`msquic.dll` `MsQuicOpenVersion(2)` con `QUIC_EXECUTION_PROFILE_TYPE_MAX_THROUGHPUT` / `LOW_LATENCY`, `Schannel` TLS 1.3 `0-RTT` y descarga `WinSock2` `UDP_SEND_MSG_SIZE` `USO` + `UDP_RECV_MAX_COALESCED_SIZE` `URO`)** en **Windows 10 2004+ (`Build 19041+`)** para sesiones `HTTP/3`, `QPACK` y `WebTransport` de ultra-alto rendimiento sin pausas GC, y `Windows10WinsockQwaveAudioVideoRtcPlan` habilita el subsistema **Quality Windows Audio/Video Experience (`qWAVE`: `QOS2.dll!QOSCreateHandle` + `QOSAddSocketToFlow` con `QOSFlowTrafficTypeAudioVideo = 2` marcando tramas `DSCP 46` Expedited Forwarding + `QOSSetFlow` `QOSSetOutgoingRate` de *pacing* por hardware y `Ws2_32.dll!WSAIoctl` `SIO_UDP_CONNRESET = 0x9800000C`)** en **Windows 10** para pasarelas multimedia `WebRTC ICE/STUN/TURN/SRTP`, controladores `Redfish/IPMI` y automatización de semiconductores `SEMI HSMS/SECS-II` sin pausas GC, además de **`Windows10DirectMlDxcoreNpuComputePlan` (`DirectML.dll!DMLCreateDevice1` `DML_FEATURE_LEVEL_5_0 = 0x00005000` + enumeración headless `dxcore.dll!DXCoreCreateAdapterFactory` `DXCORE_ADAPTER_ATTRIBUTE_D3D12_CORE_COMPUTE` MCDM NPU/GPU + colas dedicadas `D3D12_COMMAND_LIST_TYPE_COMPUTE = 2` y heap `D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE = 0x00000001`)** en **Windows 10** para relés sincrofasoriales `IEEE C37.118.2`, inferencia genómica `CRISPR-Cas9` y detección de anomalías `DNSSEC/CT` sin sobrecarga de sesión interactiva de escritorio, y **`Windows10FilterManagerMinifilterPortPlan` (`FltMgr.sys!FltCreateCommunicationPort` + `FltLib.dll!FilterConnectCommunicationPort` con `FLT_PORT_ALL_ACCESS = 0x001F0001`, banda oficial `FSFilter Activity Monitor` `360000..=389999` y completado asíncrono `OVERLAPPED` `IOCP` `FilterGetMessage` / `FilterReplyMessage`)** en **Windows 10** para auditoría determinista de integridad de ficheros `CENELEC SIL-4`, custodia de claves `ETSI QKD 014` y telemetría óptica `ITU-T G.709 OTN` sin bloqueos síncronos en modo usuario, y **`Windows10WinSCardPcscApduChannelPlan` (`winscard.dll!SCardEstablishContext` `SCARD_SCOPE_SYSTEM = 0x00000002` + `SCardConnectW` `SCARD_PROTOCOL_T1 = 0x00000002` + transacciones exclusivas `SCardBeginTransaction` / `SCardTransmit` APDU extendido hasta `65544 B` sobre el servicio `SCardSvr`)** en **Windows 10** para autenticación con tarjetas inteligentes `PIV / CAC / DNIe / JavaCard ISO 7816-4` de operadores de sala de control nuclear y tokens HSM de aprovisionamiento `LoRaWAN / FiRa UWB` sin demonios PKCS#11 intermedios ni sobrecarga JNI, y **`Windows10WinUsbRawIoBulkPipePlan` (`winusb.dll!WinUsb_Initialize` + `WinUsb_SetPipePolicy` con `AUTO_CLEAR_STALL = 0x02` y `RAW_IO = 0x07` + lecturas DMA asíncronas `WinUsb_ReadPipe` `OVERLAPPED` alineadas a múltiplos de paquete USB Bulk de `512 B` sin serialización en el controlador de modo kernel)** en **Windows 10** para receptores SDR `1090ES ADS-B`, transductores médicos `IEC 60601` de alta tasa y sondas automotrices `ISO 13400 DoIP / ASAM XCP` sin copias intermedias ni pausas GC, y **`Windows10SerialRs485ToggleUartPlan` (`kernel32.dll!SetCommState` `DCB.fRtsControl = RTS_CONTROL_TOGGLE = 0x03` + `DeviceIoControl` `IOCTL_SERIAL_SET_QUEUE_SIZE = 0x001B0008` + temporizadores deterministas `SetCommTimeouts` sobre el controlador en modo kernel `Serial.sys`)** en **Windows 10** para conmutación automática de línea `DE/RE` en buses diferenciales `TIA/EIA-485` hacia módems submarinos `ISO 13628-6 BOP`, portales `GS1 EPC Gen2v2 RFID` y controladores `VDA 5050` sin latencia de conmutación en espacio de usuario ni pausas GC.
