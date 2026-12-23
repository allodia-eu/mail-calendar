# Windows finds every stored account, whatever happens to its list of them

Platforms: windows
Bump: patch

> The list of accounts in Credential Manager was one more credential, overwritten in place, and one
> that could not be read counted as an empty one: the next account saved replaced it and the others
> were gone. The accounts are now found by asking Credential Manager for them, and the list only
> sorts them, so an account that list had lost comes back. The list is repaired at every launch, for
> somebody who goes back to an earlier version. A credential that cannot be read is reported and kept,
> a refused write puts back what was there, an erase that failed says so, and two running copies of the
> app take turns. This release also reads the format a later one stores accounts in
> (docs/credential-record.md). A store that cannot be read at launch opens nothing and offers Retry,
> where it used to read as a first run, and accounts a newer version stored ask for an update.

**English**

```
On Windows, an interruption while the app saves its list of accounts no longer makes accounts disappear, and accounts that had gone missing this way may come back.
```

**Nederlands**

```
Op Windows verdwijnen accounts niet meer als de app wordt onderbroken terwijl die de lijst met accounts opslaat, en accounts die zo waren verdwenen, kunnen terugkomen.
```

**Deutsch**

```
Unter Windows verschwinden Konten nicht mehr, wenn die App beim Speichern ihrer Kontenliste unterbrochen wird, und so verschwundene Konten können wieder erscheinen.
```

**Français**

```
Sous Windows, une interruption pendant l’enregistrement de la liste des comptes ne fait plus disparaître de comptes, et ceux qui avaient ainsi disparu peuvent revenir.
```

**Español**

```
En Windows, las cuentas ya no desaparecen si la aplicación se interrumpe mientras guarda su lista de cuentas, y las que habían desaparecido así pueden volver.
```

**Italiano**

```
Su Windows gli account non scompaiono più se l’app viene interrotta mentre ne salva l’elenco, e quelli scomparsi in questo modo possono ritornare.
```

**Português**

```
No Windows, as contas já não desaparecem quando a aplicação é interrompida enquanto guarda a lista de contas, e as que tinham desaparecido assim podem voltar.
```
