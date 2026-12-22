# Live catalog fixture

Original fixture for disposable CUBRID servers. It is not derived from any
customer schema. Load it into an empty database in this order:

| File | Run as | Creates |
|---|---|---|
| `01-users.sql` | `dba` | Users `alice`, `bob` and `carol` (ordinary members of `PUBLIC`) |
| `02-alice.sql` | `alice` | Tables `parent` (composite primary key), `child` (composite foreign key, unique key, descending, function, filtered and prefix indexes) and the quoted `"Order Item"`, view `v_parent`, serial `s_alice`; grants `SELECT` on `child` and `v_parent` to `bob` |
| `03-carol.sql` | `carol` | Table `secret`, view `v_secret` and serial `s_carol`, none granted |

`bob` is the ordinary reader: he owns nothing and holds two grants.
`probe.sql` is the query set recorded in
[the visibility research](../../../docs/research/0001-catalog-visibility.md).

The passwords are synthetic and only valid inside a throwaway container.
