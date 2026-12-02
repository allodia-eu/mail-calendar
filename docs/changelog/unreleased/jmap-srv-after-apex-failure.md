# JMAP found through DNS when the domain's own website does not answer

Platforms: macos, ios, windows, android, linux
Bump: patch

> The JMAP probe followed the `_jmap._tcp` SRV record only after a clean miss on the domain's
> own `.well-known/jmap`. A domain whose bare name runs no web server, or serves a certificate
> for another host, fails there on transport, which was taken as the device being offline, so
> the SRV record was never read and setup fell through to IMAP. The SRV record is now followed
> after a transport failure too; without an SRV hit the network error still stands.

**English**

```
Adding an account now finds a JMAP server announced in the domain's DNS records even when the domain's own website does not answer, instead of setting the account up as IMAP.
```

**Nederlands**

```
Bij het toevoegen van een account wordt een JMAP-server die in de DNS-records van het domein staat nu ook gevonden als de website van het domein zelf niet antwoordt, in plaats van het account als IMAP in te stellen.
```

**Deutsch**

```
Beim Hinzufügen eines Kontos wird ein JMAP-Server, der in den DNS-Einträgen der Domain angegeben ist, jetzt auch gefunden, wenn die Website der Domain selbst nicht antwortet, statt das Konto als IMAP einzurichten.
```

**Français**

```
L'ajout d'un compte trouve désormais un serveur JMAP annoncé dans les enregistrements DNS du domaine, même lorsque le site web du domaine ne répond pas, au lieu de configurer le compte en IMAP.
```

**Español**

```
Al añadir una cuenta, ahora se encuentra un servidor JMAP anunciado en los registros DNS del dominio aunque el sitio web del propio dominio no responda, en lugar de configurar la cuenta como IMAP.
```

**Italiano**

```
Quando si aggiunge un account, ora viene trovato un server JMAP indicato nei record DNS del dominio anche se il sito web del dominio non risponde, invece di configurare l'account come IMAP.
```

**Português**

```
Ao adicionar uma conta, passa a ser encontrado um servidor JMAP indicado nos registos DNS do domínio mesmo quando o site do próprio domínio não responde, em vez de configurar a conta como IMAP.
```
