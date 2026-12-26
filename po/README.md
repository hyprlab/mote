# Translating Mote

Mote's interface text is translated with gettext. Everything a translator
needs is in this directory; no Rust knowledge is required, and no source
file has to be touched. The languages Mote has, and who gave them, are in
[CREDITS.md](../docs/CREDITS.md#translations).

## Updating a language

There is no need to work through the whole `<lang>.po`. The strings a language
still needs are in [`todo/`](todo), in files of at most 100: `todo/fr-1.po`,
`todo/fr-2.po` and so on. A language with no file there is complete.

1. Download any of your language's files from
   [`po/todo` on GitHub](https://github.com/hyprlab/mote/tree/main/po/todo).
   One is enough: they don't depend on each other.
2. Fill in the empty `msgstr` lines, in [Poedit](https://poedit.net),
   Gtranslator or a text editor. Leave the `msgid` lines as they are, since
   that is how a translation finds its string. See
   [What to keep](#what-to-keep).
3. Send back only that file, under the same name, as a pull request to `main`.
   No Git is needed: open the file on GitHub, choose the pencil, replace the
   text with yours and propose the change. It is merged into `<lang>.po` for
   you. Strings left empty are asked for again.

To correct a translation that is already there, edit `<lang>.po` itself.

## Adding a language

1. Create `<lang>.po` from the template, `mote.pot`
   ([download](https://raw.githubusercontent.com/hyprlab/mote/main/po/mote.pot)),
   where `<lang>` is the language code (`de` for German, `es` for Spanish,
   `pt_BR` for Brazilian Portuguese; add a region only when it matters):

       msginit --locale=de --input=mote.pot --output=de.po

   or open the template in Poedit or Gtranslator, pick the language when
   asked, and save it as `de.po`.
2. Translate as much as you like. An empty string shows in English, and the
   rest is split into files in `todo/` once the language is in.
3. Check it compiles: `msgfmt --check de.po -o /dev/null`, or Poedit's
   Validate.
4. Send `de.po` as a pull request to `main`, with the language code added to
   `LINGUAS` (one per line). You can also attach it to the
   [translations issue](https://github.com/hyprlab/mote/issues/2),
   renamed to `de.po.txt` since GitHub accepts no `.po`.

## What to keep

- Keep the `{placeholders}` exactly as they are (they are filled in when the
  app runs), but move them around to suit the language.
- Strings with two forms are plurals, like "1 connection" and "3
  connections". Give as many forms as the language uses; Poedit shows the
  right number of slots once the language is picked.
- Labels for settings and buttons can be short. The longer strings are
  explanations under a setting.
- Key names such as Ctrl+Alt+Delete can follow what the language's keyboards
  print. Protocol and product names (RDP, SSH, GNOME Remote Desktop, xrdp,
  KRdp) stay as they are.
- Leave anything uncertain empty. It is asked for again.

## Once it is sent

The maintainer takes it from there: merges it against the current template,
adds the language and its translator to the credits, and builds a beta so
it can be checked in the app. Credit goes to the GitHub account that sent
it, in the About window, [CREDITS.md](../docs/CREDITS.md) and the release
notes.

## Trying a translation in the app

From a source checkout:

    tools/po-todo.sh merge fr-1.po     # a file from todo/, into fr.po
    tools/build-locale.sh              # compiles po/*.po for a source-tree run
    LANG=fr_FR.UTF-8 ./target/debug/mote

The app follows the desktop's language. The Flatpak, the RPM, the Debian
package and the AppImage all compile `po/*.po` into their own catalogues.

## For maintainers

`tools/update-pot.sh` regenerates `mote.pot` from the source (through `xtr`,
the Rust-aware xgettext: `cargo install xtr`), then refreshes every `.po` and
the files in `todo/` against it. Run it whenever strings change and before a
release, so translators see the current set. A string whose English changed is
asked for again with an empty slot, and one the app no longer uses is removed:
the Git history has the old translation.

`tools/po-todo.sh merge fr-1.po fr-2.po` puts files a translator sent back into
`fr.po` and takes those strings out of `todo/`. It accepts a whole `fr.po` as
well, never replaces a translation with an empty one, and lists any string
that matches nothing in the app.

In the code, user-facing strings go through the helpers in `src/i18n.rs`:
`i18n("...")`, `i18n_f` for named placeholders, `ni18n_f` for plurals, and
`i18n_noop` for tables of literals translated where they are shown.

A translation is landed by hand rather than merged from its branch, which
is often made against an older `main`:

1. Merge the file into the catalog with `tools/po-todo.sh merge`, as above,
   and read the change: from an older file, put back any correction made since.
   A new language goes into `po/` and `LINGUAS` instead, then run
   `tools/update-pot.sh`.
2. `msgfmt --check --statistics <lang>.po -o /dev/null`, and run the app in
   the language.
3. Credit the translator in `data/TRANSLATORS` and in
   [CREDITS.md](../docs/CREDITS.md#translations).
4. Commit as `feat(i18n): add the <Language> translation (#<n>)`, or
   `chore(i18n): update the <Language> translation (#<n>)`, crediting the
   translator with a trailer:
   `Co-Authored-By: <Name> <<id>+<login>@users.noreply.github.com>`
   (`gh api users/<login> --jq .id`; see
   [CONTRIBUTING.md](../docs/CONTRIBUTING.md#landing-a-contribution)).
5. The pull request closes with the release that carries it, saying what was
   changed on the way in and which strings are left.
