# Text the calendar cannot read no longer closes the app

Platforms: all
Bump: patch

> Two readers in the core cut text by bytes: the one for a calendar's colour, which a server sends
> as it likes, and the one for a time typed into an event. A cut inside a character of several
> bytes, such as an accented letter, ended the app. Both now say that the text names no colour or
> no time, which every client already handles.

**English**

```
Fixed: the app could close when a server sent a calendar colour it could not read, or when you typed an accented letter into an event's time.
```

**Nederlands**

```
Opgelost: de app kon sluiten als een server een onleesbare agendakleur stuurde, of als je een letter met een accent in de tijd van een afspraak typte.
```

**Deutsch**

```
Behoben: Die App konnte sich schließen, wenn ein Server eine nicht lesbare Kalenderfarbe sendete oder wenn Sie einen Buchstaben mit Akzent in die Uhrzeit eines Termins eingaben.
```

**Français**

```
Corrigé : l'application pouvait se fermer lorsqu'un serveur envoyait une couleur de calendrier illisible, ou lorsque vous saisissiez une lettre accentuée dans l'heure d'un événement.
```

**Español**

```
Corregido: la aplicación podía cerrarse cuando un servidor enviaba un color de calendario ilegible, o cuando escribía una letra con tilde en la hora de un evento.
```

**Italiano**

```
Corretto: l'app poteva chiudersi quando un server inviava un colore del calendario illeggibile, o quando si digitava una lettera accentata nell'ora di un evento.
```

**Português**

```
Corrigido: a aplicação podia fechar-se quando um servidor enviava uma cor de calendário ilegível, ou quando escrevia uma letra acentuada na hora de um evento.
```
