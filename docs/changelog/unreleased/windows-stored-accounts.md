# Windows finds every stored account, whatever happens to its list of them

Platforms: windows
Bump: patch

> The list of accounts in Credential Manager was one more credential, overwritten in place, and one
> that could not be read counted as an empty one: the next account saved replaced it and the others
> were gone. The accounts are now found by asking Credential Manager for them, and the list only
> sorts them. A credential that cannot be read is reported and kept, an erase that failed says so,
> and two running copies of the app take turns. This release also reads the format a later one
> stores accounts in (docs/credential-record.md). A store that cannot be listed at launch opens nothing
> and offers Retry, where it used to read as a first run.

**English**

```
Accounts on Windows no longer disappear when the app is interrupted while saving its list of accounts. If they cannot be read, the app says so and lets you try again.
```

**Nederlands**

```
Accounts op Windows verdwijnen niet meer als de app wordt onderbroken terwijl die de lijst met accounts opslaat. Kunnen ze niet worden gelezen, dan meldt de app dat en kun je het opnieuw proberen.
```

**Deutsch**

```
Konten unter Windows verschwinden nicht mehr, wenn die App beim Speichern ihrer Kontenliste unterbrochen wird. Können sie nicht gelesen werden, weist die App darauf hin, und Sie können es erneut versuchen.
```

**Français**

```
Sous Windows, les comptes ne disparaissent plus lorsque l’application est interrompue pendant l’enregistrement de sa liste de comptes. S’ils ne peuvent pas être lus, l’application le signale et vous pouvez réessayer.
```

**Español**

```
En Windows, las cuentas ya no desaparecen si la aplicación se interrumpe mientras guarda su lista de cuentas. Si no se pueden leer, la aplicación lo indica y puedes reintentarlo.
```

**Italiano**

```
Su Windows gli account non scompaiono più se l’app viene interrotta mentre salva il proprio elenco di account. Se non è possibile leggerli, l’app lo segnala e puoi riprovare.
```

**Português**

```
No Windows, as contas já não desaparecem quando a aplicação é interrompida enquanto guarda a sua lista de contas. Se não for possível lê-las, a aplicação avisa e pode tentar de novo.
```
