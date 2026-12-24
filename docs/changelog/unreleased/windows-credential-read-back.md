# Windows notices a sign-in that was not stored or not removed

Platforms: windows
Bump: patch

> Credential Manager can report a write or a delete that it did not do, where several apps write at
> once. The app then took a renewed sign-in for stored, or a removed account for gone, and found the
> earlier state at the next launch. Each write and delete is now read back, and one that was not done
> is reported like any other refusal (docs/credential-record.md, section 3).

**English**

```
On Windows, the app now notices when a renewed sign-in was not saved or an account was not removed, instead of carrying on as if it had been.
```

**Nederlands**

```
Op Windows merkt de app nu wanneer een vernieuwde aanmelding niet is opgeslagen of een account niet is verwijderd, in plaats van door te gaan alsof dat wel zo is.
```

**Deutsch**

```
Unter Windows bemerkt die App nun, wenn eine erneuerte Anmeldung nicht gespeichert oder ein Konto nicht entfernt wurde, statt so fortzufahren, als wäre es geschehen.
```

**Français**

```
Sous Windows, l’application remarque désormais qu’une connexion renouvelée n’a pas été enregistrée ou qu’un compte n’a pas été supprimé, au lieu de continuer comme si c’était fait.
```

**Español**

```
En Windows, la aplicación detecta ahora si no se ha guardado un inicio de sesión renovado o no se ha eliminado una cuenta, en lugar de continuar como si se hubiera hecho.
```

**Italiano**

```
Su Windows l’app ora si accorge se un accesso rinnovato non è stato salvato o un account non è stato rimosso, invece di proseguire come se lo fosse.
```

**Português**

```
No Windows, a aplicação deteta agora quando um início de sessão renovado não foi guardado ou uma conta não foi removida, em vez de continuar como se tivesse sido.
```
