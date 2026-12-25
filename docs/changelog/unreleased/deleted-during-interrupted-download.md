# A message deleted during an interrupted first download no longer stays

Platforms: all
Bump: patch

> A first download whose connection died partway was made again at once, and a message deleted
> between the two attempts could stay in the list for good, since no later sync named it. Where the
> server lists a whole mailbox (a Microsoft 365 folder, a JMAP account, a Google account read over
> IMAP), the messages both attempts saw counted as present; only what the attempt that ended listed
> counts now. On an IMAP server that reports deletions since a point in time, the second attempt
> started over and, cut off too, had moved that point past the deletion; it now goes on from the
> last point stored. JMAP mail is now read through the engine's feed: a sync of changes goes on
> from the last page stored, and a first download that is cut off is made again once and otherwise
> starts over.

**English**

```
A message deleted elsewhere while a dropped connection interrupted the first download of your mail no longer stays in the list.
```

**Nederlands**

```
Een bericht dat elders is verwijderd terwijl een weggevallen verbinding de eerste download van je mail onderbrak, blijft niet meer in de lijst staan.
```

**Deutsch**

```
Eine Nachricht, die anderswo gelöscht wurde, während eine abgebrochene Verbindung das erste Laden Ihrer E-Mails unterbrach, bleibt nicht mehr in der Liste stehen.
```

**Français**

```
Un message supprimé ailleurs pendant qu'une coupure de connexion interrompait le premier téléchargement de vos e-mails ne reste plus dans la liste.
```

**Español**

```
Un mensaje eliminado en otro lugar mientras un corte de la conexión interrumpía la primera descarga de tu correo ya no permanece en la lista.
```

**Italiano**

```
Un messaggio eliminato altrove mentre una connessione caduta interrompeva il primo download della tua posta non resta più nell'elenco.
```

**Português**

```
Uma mensagem eliminada noutro local enquanto uma quebra de ligação interrompia a primeira transferência do seu correio já não permanece na lista.
```
