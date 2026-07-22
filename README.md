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

2. **The `pgdap` binary** on your PATH:

   ```sh
   cd /path/to/pgdap
   cargo install --path .
   ```

   Or point Zed at a specific binary in `settings.json`:

   ```json
   { "dap": { "pgdap": { "binary": "/path/to/pgdap" } } }
   ```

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

Prefer keeping the password out of `debug.json`. If `connectionString` has no
`password=`, pgdap falls back to the `PGPASSWORD` environment variable; the
extension forwards `PGPASSWORD` from your login shell environment to pgdap
automatically. So:

```sh
# e.g. in ~/.zshenv or your secret manager's shell hook
export PGPASSWORD=secret
```

and `connectionString: "host=127.0.0.1 dbname=app user=me"` is enough.
Inline `password=…` (or `postgres://user:pass@host/db`) still works.

## Limitations

Inherited from pgdap v1: launch only (no attach), `stepOut` approximated with
step-over, `evaluate` resolves variable names only, breakpoints map onto the
entry function. See the pgdap README for details.
