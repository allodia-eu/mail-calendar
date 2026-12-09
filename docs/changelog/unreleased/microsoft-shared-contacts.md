# Contacts of a Microsoft 365 shared mailbox

Platforms: macos, ios, windows, android, linux
Bump: minor

> A Microsoft store held mail and calendars but never contacts, because the Graph contacts
> adapter opened only the signed-in user's folders. Adding a shared mailbox by address now also
> checks its contacts (`/users/{address}/contactFolders/contacts`) and opens its folders as
> address books of its own, with `Contacts.ReadWrite.Shared` asked for only while the shared
> use and contacts are both chosen. An account signed in before this gains them after signing in
> again and adding the mailbox again (docs/shared-mailboxes.md rules 2 and 12).

**English**

```
A shared mailbox added to a Microsoft 365 account now brings its contacts too, as address books of their own.
```

**Nederlands**

```
Een gedeelde mailbox die je aan een Microsoft 365-account toevoegt, brengt nu ook zijn contacten mee, als eigen adresboeken.
```

**Deutsch**

```
Ein freigegebenes Postfach, das Sie einem Microsoft 365-Konto hinzufügen, bringt jetzt auch seine Kontakte mit, als eigene Adressbücher.
```

**Français**

```
Une boîte aux lettres partagée ajoutée à un compte Microsoft 365 apporte désormais aussi ses contacts, dans des carnets d’adresses distincts.
```

**Español**

```
Un buzón compartido que añadas a una cuenta de Microsoft 365 incluye ahora también sus contactos, en libretas de direcciones propias.
```

**Italiano**

```
Una casella di posta condivisa aggiunta a un account Microsoft 365 porta ora anche i suoi contatti, in rubriche proprie.
```

**Português**

```
Uma caixa de correio partilhada adicionada a uma conta Microsoft 365 traz agora também os seus contactos, em livros de endereços próprios.
```
