# bones

`bones` prints tree-sitter definitions as `path\0line:definition` records.
It is designed to be composed with `rg`, `fzf`, and Emacs/Consult.

## Usage

```sh
bones [OPTIONS] [SCOOP...]
```

- `SCOOP` defaults to `.`
- `--null` separates path and location with NUL (recommended for Emacs)
- `--column` includes the definition column
- `--align N` pads the location field
- `--color auto|always|never`
- `--log-file FILE`

## Query mode

`--query` reads `path:line[:column]` records from stdin, parses each file
once, and prints the enclosing definition:

```sh
$ printf '%s\n' 'src/lib.rs:42:5' | bones --query
src/lib.rs:42:5	module::function
```

This is intended for tools such as super-hint that need function context for
search results without invoking Emacs `which-function` for every hit.
