# zed_pgdap — PostgreSQL PL/pgSQL debugging for Zed

A Zed [debugger extension](https://zed.dev/docs/extensions/debugger-extensions)
that debugs PL/pgSQL functions through EnterpriseDB's
[pldebugger](https://github.com/EnterpriseDB/pldebugger), using the
[pgdap](../pgdap) Debug Adapter Protocol server.

```
 Zed ──DAP (stdio)──▶ pgdap ──SQL (pldbg_* proxy API)──▶ PostgreSQL
```

Breakpoints, stepping (in/over), stack, variables, hover evaluation, and
editing variable values — inside Zed's native debugger UI.

## Prerequisites

1. **pldebugger on the server.** In `postgresql.conf`:

   ```conf
   shared_preload_libraries = 'plugin_debugger'
   ```

   restart PostgreSQL, then in the target database:

   ```sql
   CREATE EXTENSION pldbgapi;
   ```

2. **The `pgdap` binary.** By default the extension downloads a prebuilt
   binary from [gintsgints/pgdap releases](https://github.com/gintsgints/pgdap/releases)
   (macOS and Linux, aarch64/x86_64) on first debug and caches it. No manual
   step required.

   To use your own build instead, put it on PATH:

   ```sh
   cd /path/to/pgdap
   cargo install --path .
   ```

   Or point Zed at a specific binary in `settings.json` (also required on
   Windows, which has no prebuilt binary):

   ```json
   { "dap": { "pgdap": { "binary": "/path/to/pgdap" } } }
   ```

   Resolution order: `settings.json` binary → `pgdap` on PATH → downloaded release.

## Install (dev)

In Zed: `zed: install dev extension` → select this directory. Zed compiles the
extension to WebAssembly itself; you only need a Rust toolchain.

## Usage

Create `.zed/debug.json` in your project:

```jsonc
[
  {
    "adapter": "pgdap",
    "label": "Debug add()",
    "request": "launch",
    "connectionString": "host=127.0.0.1 port=5432 dbname=app user=me password=secret",
    "function": "public.add(int, int)",
    "args": [2, 3],
    "stopOnEntry": true
  }
]
```

Then `debugger: start` (or the debug panel) and pick the scenario. pgdap opens
a control connection, sets a global breakpoint on `function`, calls it with
`args` on a second connection, and attaches when it traps.

### Breakpoints in .sql files

Keep the `CREATE FUNCTION` source in a `.sql` file inside the worktree and
deploy it as-is (`psql -f file.sql`). pgdap matches each function's body
(`pg_proc.prosrc`) against the worktree's `.sql` files, so:

- breakpoints set in Zed's gutter on body lines are verified and hit;
- when stopped, Zed highlights the real file and line, steps track it.

If the file text no longer matches the deployed body, the function falls back
to a virtual document, which Zed cannot display — redeploy the file to fix.
`sourceDirs` (array of paths) overrides which directories are scanned.

### Launch fields

| field              | type   | required | meaning                                          |
|--------------------|--------|----------|--------------------------------------------------|
| `connectionString` | string | yes      | libpq connection string                          |
| `function`         | string | yes      | target signature, e.g. `public.add(int, int)`    |
| `args`             | array  | no       | call arguments (JSON → SQL literals)             |
| `stopOnEntry`      | bool   | no       | stop at first line instead of first breakpoint   |
| `lineOffset`       | int    | no       | correction added to reported line numbers        |
| `log`              | bool   | no       | run pgdap with `RUST_LOG=debug`                  |

### Passwords

Prefer keeping the password out of `debug.json`. With no `password=` in
`connectionString`, pgdap falls back to (in order):

1. `PGPASSWORD` — the extension forwards it from your login shell environment
   (`~/.zshenv` etc.) to pgdap automatically;
2. `~/.pgpass` (libpq format, `PGPASSFILE` respected) — host/port/db/user must
   match the entry exactly, e.g. `localhost:5433:app:me:secret` needs
   `host=localhost`, not `127.0.0.1`.

Inline `password=…` (or `postgres://user:pass@host/db`) still works.

## Limitations

Inherited from pgdap: launch only (no attach), `stepOut` approximated with
step-over, `evaluate` resolves variable names only. Breakpoints and stopped
lines show in real `.sql` files only while the deployed function body matches
the file (see *Breakpoints in .sql files*); Zed cannot display adapter-served
virtual sources. See the pgdap README for details.
