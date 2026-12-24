# Windows keeps an account whole when saving it is interrupted

Platforms: windows
Bump: patch

> Every account moves into two self-checking slots at the first launch (docs/credential-record.md,
> section 3): a write fills the slot that is not current and becomes the value with its last piece, so
> a process killed at any point leaves the whole earlier or the whole new sign-in. Somebody who goes
> back to a version that knows no slots (0.24.0 or before) sees no account there, and has them all
> again after the next update.

**English**

```
On Windows, closing or losing the app while it saves an account no longer damages that account or makes you sign in to it again.
```

**Nederlands**

```
Op Windows raakt een account niet meer beschadigd als de app stopt terwijl die het account opslaat, en je hoeft daarna niet opnieuw in te loggen.
```

**Deutsch**

```
Unter Windows wird ein Konto nicht mehr beschädigt, wenn die App beim Speichern des Kontos beendet wird, und Sie müssen sich danach nicht erneut anmelden.
```

**Français**

```
Sous Windows, si l’application s’arrête pendant l’enregistrement d’un compte, ce compte n’est plus endommagé et vous n’avez plus à vous y reconnecter.
```

**Español**

```
En Windows, si la aplicación se cierra mientras guarda una cuenta, esa cuenta ya no se daña ni hay que volver a iniciar sesión en ella.
```

**Italiano**

```
Su Windows, se l’app si chiude mentre salva un account, l’account non viene più danneggiato e non occorre accedere di nuovo.
```

**Português**

```
No Windows, se a aplicação terminar enquanto guarda uma conta, essa conta já não fica danificada nem é preciso iniciar sessão de novo.
```
