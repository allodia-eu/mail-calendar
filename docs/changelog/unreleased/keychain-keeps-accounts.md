# A Keychain that does not answer no longer hides stored accounts

Platforms: macos, ios
Bump: patch

> The Keychain holds one item per account and an index with their order. A failed index read was
> taken for an empty index, so the next token rotation or removal wrote an index without the other
> accounts, and the next launch opened on the add-an-account screen. Now only "not found" is empty,
> a rotation leaves the index alone, and an index that is lost, damaged or short is completed from
> the items. Completing it brings back the accounts a lost index hid, and an account whose add was
> refused because the index could not be written, although its own item was. An account whose
> removal could not erase its item was never one of these: it stayed in the index, and so on
> screen.

**English**

```
A device that could not open its secure storage for a moment no longer makes stored accounts disappear. The app says so and lets you try again, and accounts that had gone missing this way come back.
```

**Nederlands**

```
Als een apparaat zijn beveiligde opslag even niet kon openen, verdwijnen opgeslagen accounts niet meer. De app meldt het en je kunt het opnieuw proberen. Accounts die zo waren verdwenen, komen terug.
```

**Deutsch**

```
Konnte ein Gerät seinen sicheren Speicher kurz nicht öffnen, verschwinden gespeicherte Konten nicht mehr. Die App weist darauf hin, und Sie können es erneut versuchen. So verschwundene Konten sind wieder da.
```

**Français**

```
Si un appareil ne peut momentanément pas ouvrir son stockage sécurisé, les comptes enregistrés ne disparaissent plus. L’application le signale et vous pouvez réessayer. Les comptes ainsi disparus reviennent.
```

**Español**

```
Si un dispositivo no puede abrir por un momento su almacenamiento seguro, las cuentas guardadas ya no desaparecen. La aplicación lo indica y puedes reintentarlo. Las cuentas que habían desaparecido así vuelven.
```

**Italiano**

```
Se un dispositivo non riesce per un momento ad aprire il proprio archivio sicuro, gli account salvati non scompaiono più. L’app lo segnala e puoi riprovare. Gli account scomparsi in questo modo ritornano.
```

**Português**

```
Se um dispositivo não conseguir abrir por momentos o seu armazenamento seguro, as contas guardadas já não desaparecem. A aplicação avisa e pode tentar de novo. As contas que tinham desaparecido assim voltam.
```
