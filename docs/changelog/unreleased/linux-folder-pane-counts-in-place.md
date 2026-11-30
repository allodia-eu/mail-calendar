# Unread counts in the Linux folder pane

Platforms: linux
Bump: patch

> A change in an unread count now sets the badge of the row that is already there, where it used
> to build every row of the pane again. With sixty folders that cost about 60 ms per change, and
> the mail list waited behind it. The pane is still drawn again when its tree changes.

**English**

```
Unread counts in the folder pane update without redrawing the whole pane, so the app stays responsive while mail arrives.
```

**Nederlands**

```
Ongelezen-aantallen in het mappenpaneel worden bijgewerkt zonder het hele paneel opnieuw te tekenen, zodat de app soepel blijft terwijl er mail binnenkomt.
```

**Deutsch**

```
Ungelesen-Zähler im Ordnerbereich werden aktualisiert, ohne den ganzen Bereich neu zu zeichnen, sodass die App beim Eintreffen von E-Mails flüssig bleibt.
```

**Français**

```
Les compteurs de messages non lus du volet des dossiers se mettent à jour sans redessiner tout le volet, ce qui garde l'application fluide à l'arrivée du courrier.
```

**Español**

```
Los contadores de no leídos del panel de carpetas se actualizan sin redibujar todo el panel, de modo que la aplicación sigue fluida cuando llega correo.
```

**Italiano**

```
I contatori dei messaggi non letti nel riquadro delle cartelle si aggiornano senza ridisegnare l'intero riquadro, così l'app resta reattiva quando arriva posta.
```

**Português**

```
Os contadores de não lidas no painel de pastas atualizam-se sem redesenhar todo o painel, pelo que a aplicação se mantém fluida quando chega correio.
```
