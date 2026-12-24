# A message that arrives during a JMAP account's first download is kept

Platforms: all
Bump: patch

> The engine pin moves to take in stricter reading of a JMAP server's answers. A full read of a
> JMAP mailbox now notes the server's state before it lists the messages, so one stored in between
> is brought by the next sync, where it stayed missing until the mailbox was read in full again. An
> answer that leaves out what a sync decides by is refused, and one that names no message while it
> counts some is checked against a second listing, where either could take messages off the list. A
> stored state the server cannot read starts a full read, where every sync failed the same way.

**English**

```
A message that arrives on a JMAP account while its mail is first being downloaded is no longer missing from the list.
```

**Nederlands**

```
Een bericht dat bij een JMAP-account binnenkomt terwijl de mail voor het eerst wordt gedownload, ontbreekt niet meer in de lijst.
```

**Deutsch**

```
Eine Nachricht, die bei einem JMAP-Konto eintrifft, während dessen E-Mails zum ersten Mal geladen werden, fehlt nicht mehr in der Liste.
```

**Français**

```
Un message qui arrive sur un compte JMAP pendant le premier téléchargement de son courrier ne manque plus dans la liste.
```

**Español**

```
Un mensaje que llega a una cuenta JMAP mientras se descarga su correo por primera vez ya no falta en la lista.
```

**Italiano**

```
Un messaggio che arriva su un account JMAP mentre la posta viene scaricata per la prima volta non manca più dall’elenco.
```

**Português**

```
Uma mensagem que chega a uma conta JMAP enquanto o correio é transferido pela primeira vez já não fica a faltar na lista.
```
