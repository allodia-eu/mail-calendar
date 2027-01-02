# Post-quantum key exchange

Platforms: all
Bump: minor

> TLS runs on AWS-LC instead of ring, which has no post-quantum key exchange. Every TLS 1.3
> connection offers X25519MLKEM768 first, and a server without it gets a classical exchange as
> before. Only the key exchange changes: certificates are still signed classically, so this covers
> traffic recorded now and decrypted later.

**English**

```
Connections to your mail and calendar servers now also resist future quantum computers, where the server supports it.
```

**Nederlands**

```
Verbindingen met je mail- en agendaservers zijn nu ook bestand tegen toekomstige quantumcomputers, als de server dat ondersteunt.
```

**Deutsch**

```
Verbindungen zu Ihren E-Mail- und Kalenderservern sind jetzt auch gegen künftige Quantencomputer geschützt, sofern der Server dies unterstützt.
```

**Français**

```
Les connexions à vos serveurs de messagerie et de calendrier résistent désormais aussi aux futurs ordinateurs quantiques, si le serveur le permet.
```

**Español**

```
Las conexiones con sus servidores de correo y calendario ahora también resisten a los futuros ordenadores cuánticos, si el servidor lo admite.
```

**Italiano**

```
Le connessioni ai server di posta e calendario ora resistono anche ai futuri computer quantistici, se il server lo supporta.
```

**Português**

```
As ligações aos seus servidores de correio e calendário resistem agora também a futuros computadores quânticos, se o servidor o suportar.
```
