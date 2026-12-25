# tree-sitter-bash: a path after a quoted part of a pattern

**Title:** fix: accept a `/` after a quoted part of a case pattern

**Body:**

```sh
case "$p" in
  *"$dir"/*) echo inside ;;       # ERROR at the `/`
  */"$name"/compose.yml) ;;       # the same
esac
```

`bash -n` accepts it (#382, item 2). After the quoted or expanded part,
`_extglob_blob` takes an `extglob_pattern`, which the scanner does not start at
a `/`. It cannot do so everywhere: `/usr/*)` at the start of an item is a `word`
today. So the part after the quote may also be `_extglob_path`, an external
token aliased to `extglob_pattern`, valid nowhere else: from the `/` to a blank,
a quote, a `$`, a backquote or an operator. Inside an open group
(`@(a|"$b"/c)`) it is not returned, since the `)` there is the group's.

Test: "Case pattern with a path after a quoted part" in
`test/corpus/statements.txt`. The corpus passes, and over about 1,100 real shell
scripts no file that parsed clean has a different tree.
