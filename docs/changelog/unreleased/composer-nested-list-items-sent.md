# Sub-list items reach the sent message

Platforms: all
Bump: patch

> The composer read a sub-list only when it sat inside the item above it. A sub-list written
> directly inside the outer list (WebKit's own list editing makes that shape, and a browser draws it
> as nested bullets all the same) was skipped, so the message went out without those items; a
> sub-list wrapped in a line inside its item was flattened into that item's words, and a second
> sub-list in one item replaced the first. Each now reads as the sub-list the user saw.

**English**

```
Items in a nested list are no longer left out of a sent message.
```

**Nederlands**

```
Items in een geneste lijst ontbreken niet meer in een verzonden bericht.
```

**Deutsch**

```
Einträge einer verschachtelten Liste fehlen nicht mehr in einer gesendeten Nachricht.
```

**Français**

```
Les éléments d'une liste imbriquée ne manquent plus dans un message envoyé.
```

**Español**

```
Los elementos de una lista anidada ya no faltan en un mensaje enviado.
```

**Italiano**

```
Le voci di un elenco annidato non mancano più in un messaggio inviato.
```

**Português**

```
Os itens de uma lista aninhada já não faltam numa mensagem enviada.
```
