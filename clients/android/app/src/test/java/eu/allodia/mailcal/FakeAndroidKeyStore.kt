// An "AndroidKeyStore" provider for the JVM, whose keys live in memory and which can be made to
// fail as the real one does. Two answers matter and are the platform's own (`AndroidKeyStoreSpi`):
// `getKey` is null only for a key that is not there and throws for everything else, while
// `containsAlias` answers false for a failure too. Generating a key replaces the one under its
// alias, as on a device.
package eu.allodia.mailcal

import android.security.keystore.KeyGenParameterSpec
import java.io.InputStream
import java.io.OutputStream
import java.security.Key
import java.security.KeyStoreSpi
import java.security.Provider
import java.security.SecureRandom
import java.security.Security
import java.security.UnrecoverableKeyException
import java.security.cert.Certificate
import java.security.spec.AlgorithmParameterSpec
import java.util.Collections
import java.util.Date
import java.util.Enumeration
import javax.crypto.KeyGeneratorSpi
import javax.crypto.SecretKey
import javax.crypto.spec.SecretKeySpec

internal object FakeAndroidKeyStore {
    val keys = mutableMapOf<String, SecretKey>()

    /** Whether the Keystore answers nothing, as when its service has crashed or is busy. */
    var busy = false

    fun install() {
        reset()
        Security.removeProvider(NAME)
        Security.addProvider(FakeProvider())
    }

    fun remove() {
        reset()
        Security.removeProvider(NAME)
    }

    private fun reset() {
        keys.clear()
        busy = false
    }

    const val NAME = "AndroidKeyStore"
}

@Suppress("DEPRECATION") // The constructor taking the version as text is not in every API level.
internal class FakeProvider : Provider(FakeAndroidKeyStore.NAME, 1.0, "in-memory keys for tests") {
    init {
        put("KeyStore.AndroidKeyStore", FakeKeyStoreSpi::class.java.name)
        put("KeyGenerator.AES", FakeKeyGeneratorSpi::class.java.name)
    }
}

internal class FakeKeyGeneratorSpi : KeyGeneratorSpi() {
    private lateinit var alias: String

    override fun engineInit(params: AlgorithmParameterSpec, random: SecureRandom?) {
        alias = (params as KeyGenParameterSpec).keystoreAlias
    }

    override fun engineInit(random: SecureRandom?) = throw UnsupportedOperationException()

    override fun engineInit(keysize: Int, random: SecureRandom?) = throw UnsupportedOperationException()

    override fun engineGenerateKey(): SecretKey {
        val key = SecretKeySpec(ByteArray(32).also { SecureRandom().nextBytes(it) }, "AES")
        FakeAndroidKeyStore.keys[alias] = key
        return key
    }
}

internal class FakeKeyStoreSpi : KeyStoreSpi() {
    override fun engineGetKey(alias: String, password: CharArray?): Key? {
        if (FakeAndroidKeyStore.busy) throw UnrecoverableKeyException("Failed to obtain information about key")
        return FakeAndroidKeyStore.keys[alias]
    }

    override fun engineContainsAlias(alias: String) = !FakeAndroidKeyStore.busy && alias in FakeAndroidKeyStore.keys

    override fun engineIsKeyEntry(alias: String) = engineContainsAlias(alias)

    override fun engineDeleteEntry(alias: String) {
        FakeAndroidKeyStore.keys.remove(alias)
    }

    override fun engineAliases(): Enumeration<String> = Collections.enumeration(FakeAndroidKeyStore.keys.keys)

    override fun engineSize() = FakeAndroidKeyStore.keys.size

    override fun engineLoad(stream: InputStream?, password: CharArray?) = Unit

    override fun engineStore(stream: OutputStream?, password: CharArray?) = Unit

    override fun engineIsCertificateEntry(alias: String) = false

    override fun engineGetCertificate(alias: String): Certificate? = null

    override fun engineGetCertificateChain(alias: String): Array<Certificate>? = null

    override fun engineGetCertificateAlias(cert: Certificate?): String? = null

    override fun engineGetCreationDate(alias: String): Date? = null

    override fun engineSetKeyEntry(alias: String, key: Key, password: CharArray?, chain: Array<out Certificate>?) =
        throw UnsupportedOperationException()

    override fun engineSetKeyEntry(alias: String, key: ByteArray, chain: Array<out Certificate>?) =
        throw UnsupportedOperationException()

    override fun engineSetCertificateEntry(alias: String, cert: Certificate) = throw UnsupportedOperationException()
}
