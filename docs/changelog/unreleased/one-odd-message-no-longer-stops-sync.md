# One message the app cannot read in full no longer stops an account's sync

Platforms: all
Bump: patch

> The engine pin moves. A JMAP, Microsoft or Gmail message with a date, a Message-ID or (over JMAP)
> a keyword nobody can read is stored without it, where it failed the page it came on and the sync
> stopped at the same place every time. An IMAP connection whose command was given up before its
> answer is closed, where the next command on it could read the wrong answer and fail. A shared
> JMAP mailbox shared after the account connected is found by a fresh reading of the session.

**English**

```
An account that stopped syncing at one message with an unreadable date syncs again, and IMAP accounts no longer show errors after an action was cancelled.
```

**Nederlands**

```
Een account dat bij één bericht met een onleesbare datum stopte met synchroniseren, synchroniseert weer, en IMAP-accounts geven geen fouten meer nadat een actie is geannuleerd.
```

**Deutsch**

```
Ein Konto, dessen Synchronisierung bei einer Nachricht mit unlesbarem Datum stehen blieb, wird wieder synchronisiert, und IMAP-Konten zeigen nach einer abgebrochenen Aktion keine Fehler mehr.
```

**Français**

```
Un compte dont la synchronisation s’arrêtait à un message dont la date est illisible se synchronise de nouveau, et les comptes IMAP n’affichent plus d’erreurs après l’annulation d’une action.
```

**Español**

```
Una cuenta que dejaba de sincronizarse en un mensaje con una fecha ilegible vuelve a sincronizarse, y las cuentas IMAP ya no muestran errores tras cancelar una acción.
```

**Italiano**

```
Un account che smetteva di sincronizzarsi a un messaggio con una data illeggibile si sincronizza di nuovo, e gli account IMAP non mostrano più errori dopo l’annullamento di un’azione.
```

**Português**

```
Uma conta que deixava de sincronizar numa mensagem com uma data ilegível volta a sincronizar, e as contas IMAP já não mostram erros depois de uma ação ser cancelada.
```
