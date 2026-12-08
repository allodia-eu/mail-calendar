# Press and hold in the calendar on Android

Platforms: android
Bump: patch

> The grid's press-and-hold window closed only on a timeout, which Compose fires after 8ms without a
> pointer event. Touchscreens that report a resting finger every frame (the Galaxy S24 Ultra's, its
> contact size changing while its position does not) never left that gap, so the hold never began
> and the finger's later drift became a scroll. The event that uses up the window now starts the
> hold.

**English**

```
Pressing and holding in the calendar works again on phones whose screen reports a resting finger continuously: you can draw out a new event and move or resize an existing one.
```

**Nederlands**

```
Ingedrukt houden in de agenda werkt weer op telefoons waarvan het scherm een stilliggende vinger continu doorgeeft: je kunt weer een nieuwe afspraak uittrekken en een bestaande verplaatsen of van lengte veranderen.
```

**Deutsch**

```
Gedrückt halten im Kalender funktioniert wieder auf Telefonen, deren Bildschirm einen ruhenden Finger fortlaufend meldet: Sie können einen neuen Termin aufziehen und einen vorhandenen verschieben oder in der Länge ändern.
```

**Français**

```
L'appui long dans le calendrier fonctionne à nouveau sur les téléphones dont l'écran signale en continu un doigt immobile : vous pouvez tracer un nouvel événement et déplacer ou redimensionner un événement existant.
```

**Español**

```
Mantener pulsado en el calendario vuelve a funcionar en los teléfonos cuya pantalla informa continuamente de un dedo en reposo: puedes trazar un evento nuevo y mover o cambiar la duración de uno existente.
```

**Italiano**

```
Tenere premuto nel calendario funziona di nuovo sui telefoni il cui schermo segnala di continuo un dito fermo: puoi tracciare un nuovo evento e spostare o ridimensionare un evento esistente.
```

**Português**

```
Manter premido no calendário volta a funcionar nos telemóveis cujo ecrã comunica continuamente um dedo parado: pode desenhar um novo evento e mover ou alterar a duração de um existente.
```
