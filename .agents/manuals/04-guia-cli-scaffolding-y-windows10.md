# Manual Técnico 04 — Instalador, CLI (`cargo-linda`) y Optimización en Windows 10

## 1. Instalación Multiplataforma

### Windows 10 / 11 (PowerShell)
```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
powershell -ExecutionPolicy Bypass -File .\.agents\addons\windows10-dev-setup.ps1 -RefreshGraph
```

### Linux / macOS (POSIX sh)
```sh
sh ./install.sh
```

Requisitos verificados automáticamente por el instalador y por `cargo linda doctor`:
- **Rust estable >= 1.88.0** (`rustup default stable`).
- **Toolchain nativo**: Visual Studio 2022 Build Tools (`Desktop development with C++`, `cl.exe` / `link.exe`) en Windows 10, o `cc` (`build-essential` / Xcode CLT) en Unix.

---

## 2. Referencia Rápida de `cargo linda`

```powershell
# 1. Crear un microservicio Clean Architecture completo con PostgreSQL, .env, DBeaver y .agents
cargo linda new pedidos-api `
  --architecture clean `
  --db postgres `
  --starters web,actuator,validation,security,test `
  --port 8080 `
  --with-env `
  --dbeaver `
  --agents

# 2. Inicializar un directorio existente con Microsoft SQL Server (autenticación integrada Windows 10)
cargo linda init `
  --name erp-connector `
  --db mssql `
  --db-url "Server=localhost,1433;Database=erp;Integrated Security=true;TrustServerCertificate=true" `
  --dbeaver

# 3. Diagnosticar entorno, capas Clean Architecture, .env y migraciones
cargo linda doctor
cargo linda doctor --json

# 4. Gestionar migraciones SQL y verificar checksums FNV-1a (CRLF == LF)
cargo linda migrate add create_invoices
cargo linda migrate status

# 5. Ejecutar con recarga en caliente (.env automático y exclusión de .agents/) o abrir Initializr Web
cargo linda run --qr
cargo linda ui --port 8787 --qr
```

---

## 3. Buenas Prácticas Específicas para Windows 10

1. **Rutas largas NTFS (`LongPathsEnabled`)**: habilítalo para evitar errores en árboles profundos de dependencias:
   ```powershell
   Set-ItemProperty -Path 'HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem' -Name 'LongPathsEnabled' -Value 1
   ```
2. **Exclusión de Microsoft Defender en `target/`**: excluir la carpeta `target` del workspace reduce drásticamente los tiempos de enlazado incremental de `rustc` y `cargo linda run`.
3. **Bloqueos de archivos (`ERROR_SHARING_VIOLATION`, código OS 32)**: `cargo linda run` reintenta lecturas transitorias cuando editores en Windows 10 guardan archivos atómicamente e ignora `.agents/`, `target/` y `node_modules/` para evitar ciclos innecesarios de CPU/disco.
